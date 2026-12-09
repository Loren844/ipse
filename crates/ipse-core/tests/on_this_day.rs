//! "On this day" through the query layer: past years, rights, routine events left out
//! (issue #275).

// Test helpers may panic: a failed expectation is a failed test.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;

use ipse_core::rights::{Categories, Clients, Gateway};
use ipse_core::time::TimeZone;
use ipse_core::vault::{
    Category, Common, DateTime, EventFields, EventTime, FileType, Language, LinkOrText, MemoryFile,
    Settings, Vault, naming,
};
use jiff::civil::Date;

fn event(root: &Path, category: &str, title: &str, start: &str, place: &str, who: &[&str]) {
    let mut common = Common::new(FileType::Event, &TimeZone::UTC).unwrap();
    common.category = Category::new(category).unwrap();
    let start = EventTime::parse(start).unwrap();
    let mut fields = EventFields::new(title, start);
    fields.participants = who.iter().map(|w| LinkOrText::parse(w)).collect();
    fields.place = Some(LinkOrText::Text(place.into()));
    let path = naming::event_path(root, title, &start, &common.id).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    MemoryFile::new_event(&path, common, fields, "")
        .write()
        .unwrap();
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

fn today() -> Date {
    jiff::civil::date(2026, 12, 15)
}

#[test]
fn gives_the_events_of_past_years_on_this_day() {
    let (_dir, root, token) = vault();
    event(
        &root,
        "agenda",
        "Diner in Lisbon",
        "2025-12-15T20:00:00+01:00",
        "Lisbon",
        &["Nora"],
    );
    event(&root, "agenda", "Walk", "2024-12-15", "Park", &[]);
    event(&root, "agenda", "Other day", "2025-12-14", "Park", &[]);
    event(&root, "agenda", "Planned", "2027-12-15", "Park", &[]);
    event(&root, "agenda", "Today itself", "2026-12-15", "Park", &[]);
    let gateway = Gateway::open(&root).unwrap();
    let access = gateway.access(Some(&token)).unwrap();

    let found = access.on_this_day_at(today());
    let titles: Vec<&str> = found.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Diner in Lisbon", "Walk"],
        "the rare place first, then by year; other days, the future and today are left out"
    );
    assert_eq!(found[0].years_ago, 1);
    assert_eq!(found[0].date, "2025-12-15");
    assert_eq!(found[0].place.as_deref(), Some("Lisbon"));
    assert_eq!(found[0].with, ["Nora"]);
    assert_eq!(found[1].years_ago, 2);
}

#[test]
fn leaves_out_hidden_categories_and_crowds() {
    let (_dir, root, token) = vault();
    event(&root, "health", "Check-up", "2025-12-15", "Clinic", &[]);
    event(
        &root,
        "agenda",
        "Company party",
        "2025-12-15",
        "Hall",
        &[
            "[[a]]", "[[b]]", "[[c]]", "[[d]]", "[[e]]", "[[f]]", "[[g]]",
        ],
    );
    event(
        &root,
        "agenda",
        "Quiet lunch",
        "2025-12-15",
        "Cafe",
        &["Nora"],
    );
    let gateway = Gateway::open(&root).unwrap();
    let access = gateway.access(Some(&token)).unwrap();
    let titles: Vec<String> = access
        .on_this_day_at(today())
        .into_iter()
        .map(|e| e.title)
        .collect();
    assert_eq!(
        titles,
        ["Quiet lunch"],
        "the health event is hidden from this AI and the party is a crowd"
    );
}

#[test]
fn caps_at_five_events() {
    let (_dir, root, token) = vault();
    for year in 2019..2026 {
        event(
            &root,
            "agenda",
            &format!("Event {year}"),
            &format!("{year}-12-15"),
            &format!("Place {year}"),
            &[],
        );
    }
    let gateway = Gateway::open(&root).unwrap();
    let access = gateway.access(Some(&token)).unwrap();
    let found = access.on_this_day_at(today());
    assert_eq!(found.len(), 5);
    assert_eq!(
        found[0].title, "Event 2025",
        "rare places tie: most recent first"
    );
}
