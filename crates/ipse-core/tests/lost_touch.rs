//! People not seen in a while through the query layer: rhythm, rights, exclusions
//! (issue #273).

// Test helpers may panic: a failed expectation is a failed test.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;

use ipse_core::rights::{Categories, Clients, Gateway};
use ipse_core::time::TimeZone;
use ipse_core::vault::{
    Category, Common, DateTime, EntityFields, EventFields, EventTime, FileType, Language,
    LinkOrText, MemoryFile, Settings, Vault, naming,
};
use jiff::ToSpan;
use jiff::civil::Date;

fn today() -> Date {
    jiff::civil::date(2026, 12, 15)
}

fn days_ago(n: i64) -> Date {
    today().checked_sub(n.days()).unwrap()
}

fn person(root: &Path, category: &str, name: &str, relations: &str) {
    let mut common = Common::new(FileType::Person, &TimeZone::UTC).unwrap();
    common.category = Category::new(category).unwrap();
    let path = naming::entity_path(root, FileType::Person, Some(name), &common.id).unwrap();
    let entity = EntityFields {
        name: Some(name.to_owned()),
        ..EntityFields::default()
    };
    let body = if relations.is_empty() {
        String::new()
    } else {
        format!("\n## Relations\n\n{relations}\n")
    };
    MemoryFile::new(&path, common, Some(entity), body)
        .write()
        .unwrap();
}

fn meet(root: &Path, who: &str, title: &str, day: Date, others: &[&str]) {
    let mut common = Common::new(FileType::Event, &TimeZone::UTC).unwrap();
    common.category = Category::new("agenda").unwrap();
    let start = EventTime::Day(day);
    let mut fields = EventFields::new(title, start);
    fields.participants = std::iter::once(who)
        .chain(others.iter().copied())
        .map(|w| LinkOrText::parse(&format!("[[{w}]]")))
        .collect();
    let path = naming::event_path(root, title, &start, &common.id).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    MemoryFile::new_event(&path, common, fields, "")
        .write()
        .unwrap();
}

/// Someone seen every `gap` days, `times` times, the last `ago` days ago.
fn rhythm(root: &Path, who: &str, gap: i64, times: i64, ago: i64) {
    for n in 0..times {
        meet(
            root,
            who,
            &format!("Coffee {n}"),
            days_ago(ago + n * gap),
            &[],
        );
    }
}

fn vault() -> (tempfile::TempDir, std::path::PathBuf, String) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    Vault::init(
        &root,
        "Camille Durand",
        Settings::new(Language::En, "Europe/Paris").unwrap(),
    )
    .unwrap();
    let mut clients = Clients::load(&root).unwrap();
    let (_, token) = clients
        .add(
            "Claude",
            DateTime::now(&TimeZone::UTC),
            &Categories::default(),
            false,
        )
        .unwrap();
    (dir, root, token.expose().to_owned())
}

fn lost(root: &Path, token: &str) -> Vec<(String, i64, i64)> {
    let gateway = Gateway::open(root).unwrap();
    let access = gateway.access(Some(token)).unwrap();
    access
        .lost_touch_at(today())
        .into_iter()
        .map(|l| (l.person.name, l.days_since, l.usual_gap_days))
        .collect()
}

#[test]
fn someone_seen_every_three_weeks_then_not_for_four_months() {
    let (_dir, root, token) = vault();
    person(&root, "people", "Isabella Rossi", "");
    person(&root, "people", "Marc Petit", "");
    // Isabella: every 21 days, the last time 120 days ago.
    rhythm(&root, "isabella-rossi", 21, 6, 120);
    // Marc: every 21 days, and seen 10 days ago: not drifting.
    rhythm(&root, "marc-petit", 21, 6, 10);
    assert_eq!(
        lost(&root, &token),
        [("Isabella Rossi".to_owned(), 120, 21)]
    );
}

#[test]
fn a_few_meetings_or_a_short_silence_are_not_drifting() {
    let (_dir, root, token) = vault();
    person(&root, "people", "Few Times", "");
    person(&root, "people", "Short Silence", "");
    person(&root, "people", "Rare Friend", "");
    rhythm(&root, "few-times", 21, 3, 200);
    // Every 7 days, silent for 20: under 28 days.
    rhythm(&root, "short-silence", 7, 6, 20);
    // Every 150 days: not someone close.
    rhythm(&root, "rare-friend", 150, 5, 600);
    assert!(lost(&root, &token).is_empty());
}

#[test]
fn leaves_out_people_with_an_event_to_come_and_the_forgotten() {
    let (_dir, root, token) = vault();
    person(&root, "people", "Coming Soon", "");
    person(&root, "people", "Long Gone", "");
    rhythm(&root, "coming-soon", 21, 6, 120);
    meet(
        &root,
        "coming-soon",
        "Dinner",
        today().checked_add(5.days()).unwrap(),
        &[],
    );
    rhythm(&root, "long-gone", 21, 6, 900);
    assert!(lost(&root, &token).is_empty());
}

#[test]
fn leaves_out_former_and_hidden_relations_and_hidden_people() {
    let (_dir, root, token) = vault();
    person(&root, "people", "Old Flame", "- ex : [[camille-durand]]");
    person(
        &root,
        "people",
        "Hidden Link",
        "- friend : [[secret-place]]",
    );
    person(&root, "health", "Private One", "");
    person(
        &root,
        "people",
        "Plain Friend",
        "- friend : [[camille-durand]]",
    );
    for who in ["old-flame", "hidden-link", "private-one", "plain-friend"] {
        rhythm(&root, who, 21, 6, 120);
    }
    // A place the AI may not read.
    let mut common = Common::new(FileType::Place, &TimeZone::UTC).unwrap();
    common.category = Category::new("health").unwrap();
    let path =
        naming::entity_path(&root, FileType::Place, Some("Secret Place"), &common.id).unwrap();
    let entity = EntityFields {
        name: Some("Secret Place".to_owned()),
        ..EntityFields::default()
    };
    MemoryFile::new(&path, common, Some(entity), "")
        .write()
        .unwrap();
    let names: Vec<String> = lost(&root, &token).into_iter().map(|l| l.0).collect();
    assert_eq!(names, ["Plain Friend"]);
}

#[test]
fn leaves_out_crowds_and_caps_at_five() {
    let (_dir, root, token) = vault();
    for n in 0..7 {
        let who = format!("friend-{n}");
        person(&root, "people", &format!("Friend {n}"), "");
        rhythm(&root, &who, 14, 6, 100 + n * 10);
    }
    // Colleagues met only in crowds have no rhythm.
    person(&root, "people", "Colleague", "");
    for n in 0..6 {
        let others = ["a", "b", "c", "d", "e", "f"];
        meet(
            &root,
            "colleague",
            &format!("Party {n}"),
            days_ago(200 + n * 14),
            &others,
        );
    }
    let found = lost(&root, &token);
    assert_eq!(found.len(), 5);
    assert!(found.iter().all(|(name, _, _)| name.starts_with("Friend")));
    assert_eq!(
        found[0].0, "Friend 6",
        "the longest silence compared with the rhythm first"
    );
}
