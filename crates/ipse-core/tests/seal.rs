//! Encrypting the categories the person chose (decision 0021).

// Test helpers may panic: a failed expectation is a failed test.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use ipse_core::Error;
use ipse_core::journal::Journal;
use ipse_core::seal::{self, Key};
use ipse_core::vault::{Category, History, Language, MemoryFile, Settings, Source, Vault};
use ipse_protocol::Record;

fn init(root: &Path) -> Vault {
    Vault::init(
        root,
        "Camille Durand",
        Settings::new(Language::Fr, "Europe/Paris").unwrap(),
    )
    .unwrap()
}

fn person(root: &Path, stem: &str, n: u8, name: &str, category: &str) -> PathBuf {
    let path = root.join(format!("people/{stem}.md"));
    std::fs::write(
        &path,
        format!(
            "---\nid: 01jcx8m2p4q6r8t0v2w4y6z8{n:02}\ntype: person\ncategory: {category}\ncreated: 2026-11-01T09:00:00+01:00\nupdated: 2026-11-01T09:00:00+01:00\nname: {name}\n---\n\n## Faits\n\n- Suit Camille pour son cœur. ^f-2bge\n"
        ),
    )
    .unwrap();
    path
}

/// No journal source writes only into encrypted categories.
fn none(_: &[String]) -> Vec<String> {
    Vec::new()
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn encrypting_a_category_is_one_change_and_hides_its_files() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = init(dir.path());
    let doctor = person(dir.path(), "dr-martin", 1, "Dr Martin", "health");
    let friend = person(dir.path(), "marie", 2, "Marie", "people");
    let friend_before = text(&friend);
    let key = Key::generate();

    let switched = seal::encrypt(&mut vault, "health", &key, &none).unwrap();
    assert_eq!(switched.files, [PathBuf::from("people/dr-martin.md")]);
    assert_eq!(vault.settings().encrypted(), ["health"]);
    assert_eq!(vault.settings().recipient(), Some(key.recipient().as_str()));

    let on_disk = text(&doctor);
    assert!(on_disk.starts_with(
        "---\nid: 01jcx8m2p4q6r8t0v2w4y6z801\ntype: person\ncategory: health\nencrypted: age\n---\nCe fichier est chiffré par Ipse (catégorie Santé). Ouvrez-le dans Ipse pour le lire.\n\n-----BEGIN AGE ENCRYPTED FILE-----\n"
    ), "{on_disk}");
    assert!(!on_disk.contains("Martin") && !on_disk.contains("cœur"));
    assert_eq!(
        text(&friend),
        friend_before,
        "other categories stay in clear"
    );

    // Ipse reads it in clear, in memory.
    let file = MemoryFile::read(&doctor).unwrap();
    assert_eq!(file.entity().unwrap().name.as_deref(), Some("Dr Martin"));
    assert!(file.body().contains("cœur"));

    let entries = History::open(dir.path()).unwrap().entries(10).unwrap();
    assert_eq!(entries[0].summary, "Encrypt Health");
    assert_eq!(entries[0].source, Some(Source::Person));
    assert_eq!(
        entries[0].files,
        [".ipse/vault.toml", "people/dr-martin.md"]
    );

    // Writing the same content again changes nothing on disk.
    assert!(!file.write().unwrap());
    assert_eq!(text(&doctor), on_disk);

    // Opened again later, the settings say so.
    let reopened = Vault::open(dir.path()).unwrap();
    assert_eq!(reopened.settings().encrypted(), ["health"]);
}

#[test]
fn without_the_key_files_are_locked_and_the_phrase_opens_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = init(dir.path());
    let doctor = person(dir.path(), "dr-martin", 1, "Dr Martin", "health");
    let key = Key::generate();
    seal::encrypt(&mut vault, "health", &key, &none).unwrap();

    // Another computer: the same folder, no key.
    seal::lock(dir.path());
    let err = MemoryFile::read(&doctor).unwrap_err();
    assert!(matches!(err, Error::Locked { .. }), "{err:?}");
    assert!(err.to_string().contains("recovery phrase"));
    assert!(!err.to_string().contains("Martin"));
    let report = ipse_core::vault::check(dir.path()).unwrap();
    assert_eq!(report.problems.len(), 1);
    assert!(report.problems[0].message.contains("recovery phrase"));
    // Everything else works.
    assert!(Vault::open(dir.path()).is_ok());

    let phrase = key.phrase().join(" ");
    seal::unlock(dir.path(), Key::from_phrase(&phrase).unwrap());
    assert_eq!(
        MemoryFile::read(&doctor)
            .unwrap()
            .entity()
            .unwrap()
            .name
            .as_deref(),
        Some("Dr Martin")
    );
    assert!(
        ipse_core::vault::check(dir.path())
            .unwrap()
            .problems
            .is_empty()
    );
}

#[test]
fn a_file_moving_in_or_out_is_encrypted_or_cleared_at_its_next_write() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = init(dir.path());
    person(dir.path(), "dr-martin", 1, "Dr Martin", "health");
    let friend = person(dir.path(), "marie", 2, "Marie", "people");
    seal::encrypt(&mut vault, "health", &Key::generate(), &none).unwrap();

    let mut file = MemoryFile::read(&friend).unwrap();
    file.common_mut().category = Category::new("health").unwrap();
    assert!(file.write().unwrap());
    assert!(seal::is_sealed(&text(&friend)));
    assert!(!text(&friend).contains("Marie"));

    let mut file = MemoryFile::read(&friend).unwrap();
    file.common_mut().category = Category::new("people").unwrap();
    assert!(file.write().unwrap());
    assert!(text(&friend).contains("name: Marie"));
}

#[test]
fn decrypting_writes_the_files_in_clear_as_one_change() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = init(dir.path());
    let doctor = person(dir.path(), "dr-martin", 1, "Dr Martin", "health");
    let before = text(&doctor);
    seal::encrypt(&mut vault, "health", &Key::generate(), &none).unwrap();

    let switched = seal::decrypt(&mut vault, "health", &none).unwrap();
    assert_eq!(switched.files, [PathBuf::from("people/dr-martin.md")]);
    assert_eq!(text(&doctor), before);
    assert!(vault.settings().encrypted().is_empty());
    let entries = History::open(dir.path()).unwrap().entries(10).unwrap();
    assert_eq!(entries[0].summary, "Decrypt Health");
}

#[test]
fn undoing_the_change_brings_the_files_back_in_clear() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = init(dir.path());
    let doctor = person(dir.path(), "dr-martin", 1, "Dr Martin", "health");
    let before = text(&doctor);
    seal::encrypt(&mut vault, "health", &Key::generate(), &none).unwrap();

    let history = vault.history().unwrap();
    let id = history.entries(1).unwrap()[0].id.clone();
    history
        .undo(&id, Source::Person, "Undo “Encrypt Health”")
        .unwrap();
    assert_eq!(text(&doctor), before);
    let settings = Vault::open(dir.path()).unwrap();
    assert!(settings.settings().encrypted().is_empty());

    // The next write sees the settings as they now are: in clear.
    let mut file = MemoryFile::read(&doctor).unwrap();
    file.set_body("\n## Faits\n\n- Cardiologue. ^f-3cde\n");
    file.write().unwrap();
    assert!(text(&doctor).contains("Cardiologue"));
}

#[test]
fn only_sensitive_categories_are_encrypted_and_with_one_key() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = init(dir.path());
    let err = seal::encrypt(&mut vault, "people", &Key::generate(), &none).unwrap_err();
    assert!(err.to_string().contains("sensitive"), "{err}");

    let key = Key::generate();
    seal::encrypt(&mut vault, "health", &key, &none).unwrap();
    let err = seal::encrypt(&mut vault, "health", &key, &none).unwrap_err();
    assert!(err.to_string().contains("already encrypted"), "{err}");
    let err = seal::encrypt(&mut vault, "home", &Key::generate(), &none).unwrap_err();
    assert!(err.to_string().contains("another key"), "{err}");
    seal::encrypt(&mut vault, "home", &key, &none).unwrap();
    assert_eq!(vault.settings().encrypted(), ["health", "home"]);
}

#[test]
fn an_encrypted_file_that_no_longer_opens_is_reported_and_left_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = init(dir.path());
    let doctor = person(dir.path(), "dr-martin", 1, "Dr Martin", "health");
    seal::encrypt(&mut vault, "health", &Key::generate(), &none).unwrap();

    // Edited in Obsidian: a letter of the block changed.
    let mut damaged = text(&doctor);
    let at = damaged.find("-----BEGIN").unwrap() + 60;
    let letter = if &damaged[at..=at] == "A" { "B" } else { "A" };
    damaged.replace_range(at..=at, letter);
    std::fs::write(&doctor, &damaged).unwrap();

    let report = ipse_core::vault::check(dir.path()).unwrap();
    assert_eq!(report.problems.len(), 1, "{report:?}");
    assert!(
        report.problems[0].message.contains("last good version"),
        "{report:?}"
    );

    // A new file at that path is refused rather than written over it.
    let other = person(dir.path(), "tmp", 3, "Dr Martin", "health");
    let clear = text(&other);
    std::fs::remove_file(&other).unwrap();
    let file = MemoryFile::parse(&doctor, &clear).unwrap();
    assert!(file.write().is_err());
    assert_eq!(text(&doctor), damaged);
}

/// The current month in UTC, `YYYY-MM`: the journal seals past months when it appends,
/// so the records of these tests are observed this month.
fn this_month() -> String {
    jiff::Timestamp::now().strftime("%Y-%m").to_string()
}

fn visit(n: u32) -> Record {
    serde_json::from_value(serde_json::json!({
        "kind": "visit",
        "op": "upsert",
        "external_id": format!("v{n}"),
        "observed_at": format!("{}-{:02}T10:00:00Z", this_month(), n),
        "data": {"place": "Cabinet médical", "lat": 48.85, "lon": 2.35},
    }))
    .unwrap()
}

#[test]
fn the_journal_of_a_location_source_is_encrypted_record_by_record() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = init(dir.path());
    let mut journal = Journal::new(dir.path());
    journal.append("timeline", &[visit(1)], None).unwrap();
    journal.append("calendar", &[visit(2)], None).unwrap();
    drop(journal);

    let key = Key::generate();
    let only_timeline = |list: &[String]| {
        if list.iter().any(|c| c == "location") {
            vec!["timeline".to_owned()]
        } else {
            Vec::new()
        }
    };
    let switched = seal::encrypt(&mut vault, "location", &key, &only_timeline).unwrap();
    assert_eq!(switched.sources, ["timeline"]);

    let month = this_month();
    let segment_of = |source: &str| {
        dir.path()
            .join(format!("journal/{source}/{}/{month}.jsonl", &month[..4]))
    };
    let segment = segment_of("timeline");
    let raw = text(&segment);
    assert!(raw.starts_with("age:"), "{raw}");
    assert!(!raw.contains("Cabinet"));
    assert!(
        text(&segment_of("calendar")).contains("Cabinet"),
        "a source that writes elsewhere keeps its journal in clear"
    );

    // New records are encrypted as they come.
    let mut journal = Journal::new(dir.path());
    journal.append("timeline", &[visit(3)], None).unwrap();
    let raw = text(&segment);
    assert_eq!(raw.lines().count(), 2);
    assert!(raw.lines().all(|l| l.starts_with("age:")));

    // Read back with the key; skipped without it.
    let read: Vec<_> = journal.read("timeline", None).unwrap().collect();
    assert_eq!(read.len(), 2);
    assert_eq!(read[1].as_ref().unwrap().external_id.as_deref(), Some("v3"));
    seal::lock(dir.path());
    let mut reader = journal.read("timeline", None).unwrap();
    assert!(reader.next().is_none());
    assert_eq!(reader.skipped_locked(), 2);
    seal::unlock(dir.path(), key);

    // Decrypting the category writes it in clear again.
    let switched = seal::decrypt(&mut vault, "location", &only_timeline).unwrap();
    assert_eq!(switched.sources, ["timeline"]);
    let raw = text(&segment);
    assert!(raw.contains("Cabinet") && !raw.contains("age:"));
    let read: Vec<_> = journal.read("timeline", None).unwrap().collect();
    assert_eq!(read.len(), 2);
}

#[test]
fn the_search_index_keeps_encrypted_files_in_a_sealed_file() {
    use ipse_core::search::{INDEX_FILE, SEALED_INDEX_FILE, SearchIndex};
    let dir = tempfile::tempdir().unwrap();
    let mut vault = init(dir.path());
    person(dir.path(), "dr-martin", 1, "Dr Martin", "health");
    person(dir.path(), "marie", 2, "Marie", "people");
    let key = Key::generate();
    seal::encrypt(&mut vault, "health", &key, &none).unwrap();

    let index = SearchIndex::load(dir.path()).unwrap();
    assert_eq!(index.search("martin", 10, |_| true).len(), 1);
    let clear = std::fs::read(dir.path().join(INDEX_FILE)).unwrap();
    let sealed = std::fs::read(dir.path().join(SEALED_INDEX_FILE)).unwrap();
    let has = |bytes: &[u8], word: &[u8]| bytes.windows(word.len()).any(|w| w == word);
    assert!(has(&clear, b"Marie"));
    assert!(!has(&clear, b"Martin") && !has(&sealed, b"Martin"));

    // Without the key: not found, and everything else is.
    seal::lock(dir.path());
    let mut index = SearchIndex::load(dir.path()).unwrap();
    assert!(index.search("martin", 10, |_| true).is_empty());
    assert_eq!(index.search("marie", 10, |_| true).len(), 1);

    // The key given, the next update reads the locked files.
    seal::unlock(dir.path(), key);
    assert!(index.changed(dir.path()).unwrap());
    index.update(dir.path()).unwrap();
    assert_eq!(index.search("martin", 10, |_| true).len(), 1);
}

#[test]
fn forgetting_the_history_of_a_category_removes_its_versions_in_clear() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = init(dir.path());
    person(dir.path(), "dr-martin", 1, "Dr Martin", "health");
    person(dir.path(), "marie", 2, "Marie", "people");
    // Recorded as the person's, in clear.
    vault.history().unwrap();
    let key = Key::generate();
    seal::encrypt(&mut vault, "health", &key, &none).unwrap();

    let history = History::open(dir.path()).unwrap();
    let before = history.entries(10).unwrap();
    assert_eq!(before[1].files, ["people/dr-martin.md", "people/marie.md"]);
    let clear = history
        .read_at(&before[1].id, "people/dr-martin.md")
        .unwrap()
        .unwrap();
    assert!(String::from_utf8_lossy(&clear).contains("Martin"));
    let clear_id =
        gix::objs::compute_hash(gix::hash::Kind::Sha1, gix::objs::Kind::Blob, &clear).unwrap();
    let hex = clear_id.to_hex().to_string();
    let loose = dir
        .path()
        .join(".git/objects")
        .join(&hex[..2])
        .join(&hex[2..]);
    assert!(loose.exists());

    let err = seal::forget_history(&vault, "people").unwrap_err();
    assert!(err.to_string().contains("not encrypted"));
    let forgotten = seal::forget_history(&vault, "health").unwrap();
    assert_eq!(forgotten.versions, 1);
    assert!(!forgotten.packed);

    let history = History::open(dir.path()).unwrap();
    let after = history.entries(10).unwrap();
    assert_eq!(after.len(), before.len(), "every change is kept");
    let summaries = |e: &[ipse_core::vault::history::Entry]| {
        e.iter().map(|e| e.summary.clone()).collect::<Vec<_>>()
    };
    assert_eq!(summaries(&after), summaries(&before));
    assert_eq!(after[1].files, ["people/marie.md"]);
    assert_eq!(after[0].files, [".ipse/vault.toml", "people/dr-martin.md"]);
    // The version in clear is no longer in .git.
    assert!(!loose.exists(), "a version in clear is left in .git");
    assert!(!dir.path().join(".git/logs").exists());
    // The memory still reads, and Ipse records the next change as usual.
    assert!(Vault::open(dir.path()).unwrap().history().is_ok());
}
