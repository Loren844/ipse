//! A Google account's sessions on recorded answers: discovery, the first read, what
//! changed, the read of each new day.

use ipse_protocol::Op;
use serde_json::json;

use super::http::recorded::Recorded;
use super::*;

const LIST: &str = "https://www.googleapis.com/calendar/v3/users/me/calendarList?maxResults=250";
const EVENTS: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events?maxResults=2500&singleEvents=false";

fn config(collections: Option<&[&str]>) -> serde_json::Map<String, Value> {
    let mut config = serde_json::Map::new();
    if let Some(collections) = collections {
        config.insert("collections".into(), json!(collections));
    }
    config
}

fn hello(config: &serde_json::Map<String, Value>) -> Asked<'_> {
    Asked {
        language: "fr",
        time_zone: "Europe/Paris",
        config,
    }
}

fn account() -> Recorded {
    Recorded::default().answer(
        LIST,
        200,
        r#"{"items":[{"id":"primary","summary":"Perso"}]}"#,
    )
}

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

#[test]
fn the_first_session_only_finds_what_to_choose() {
    let api = account();
    let synced = sync(
        GOOGLE,
        &api,
        &hello(&config(None)),
        Cursor::default(),
        false,
        at("2026-12-02T10:00:00Z"),
    )
    .unwrap();
    assert!(synced.records.is_empty());
    assert!(!synced.complete);
    assert_eq!(synced.cursor.found.len(), 2);
    assert_eq!(api.asked.borrow().len(), 1);
}

#[test]
fn chosen_calendars_are_read_whole_then_only_what_changed() {
    let api = account()
        .answer(
            EVENTS,
            200,
            r#"{"items":[{"id":"e1","iCalUID":"e1@google.com","status":"confirmed","summary":"Dîner",
                "start":{"dateTime":"2026-12-05T20:00:00+01:00","timeZone":"Europe/Paris"},
                "end":{"dateTime":"2026-12-05T23:00:00+01:00","timeZone":"Europe/Paris"}}],
               "nextSyncToken":"sync-1"}"#,
        )
        .answer(
            &format!("{EVENTS}&syncToken=sync-1"),
            200,
            r#"{"items":[{"id":"e2","iCalUID":"e2@google.com","status":"confirmed","summary":"Cinéma",
                "start":{"dateTime":"2026-12-06T20:00:00+01:00","timeZone":"Europe/Paris"}}],
               "nextSyncToken":"sync-2"}"#,
        );
    let config = config(Some(&["calendar:primary"]));
    let hello = hello(&config);

    let first = sync(
        GOOGLE,
        &api,
        &hello,
        Cursor::default(),
        false,
        at("2026-12-02T10:00:00Z"),
    )
    .unwrap();
    assert!(first.complete, "the first read is whole: what is gone goes");
    assert_eq!(first.upserts, 1);
    assert_eq!(
        first.records[0].external_id.as_deref(),
        Some("e1@google.com")
    );
    assert_eq!(first.records[0].op, Op::Upsert);
    assert_eq!(first.cursor.collections["calendar:primary"], "sync-1");

    let second = sync(
        GOOGLE,
        &api,
        &hello,
        first.cursor.clone(),
        false,
        at("2026-12-02T10:15:00Z"),
    )
    .unwrap();
    assert!(!second.complete, "only what changed: nothing is removed");
    assert_eq!(second.records.len(), 1);
    assert_eq!(
        second.records[0].external_id.as_deref(),
        Some("e2@google.com")
    );
    assert_eq!(second.cursor.collections["calendar:primary"], "sync-2");

    // The next day, everything is read again.
    let asked = api.asked.borrow().len();
    let third = sync(
        GOOGLE,
        &api,
        &hello,
        second.cursor,
        false,
        at("2026-12-03T08:00:00Z"),
    )
    .unwrap();
    assert!(third.complete);
    assert_eq!(api.asked.borrow()[asked + 1], EVENTS);
}

#[test]
fn a_refused_token_reads_everything_again() {
    let api = account()
        .answer(&format!("{EVENTS}&syncToken=old"), 410, "{}")
        .answer(EVENTS, 200, r#"{"items":[],"nextSyncToken":"fresh"}"#);
    let cursor = Cursor {
        day: Some("2026-12-02".into()),
        found: Vec::new(),
        collections: BTreeMap::from([("calendar:primary".to_owned(), "old".to_owned())]),
    };
    let config = config(Some(&["calendar:primary"]));
    let synced = sync(
        GOOGLE,
        &api,
        &hello(&config),
        cursor,
        false,
        at("2026-12-02T10:00:00Z"),
    )
    .unwrap();
    assert!(synced.complete);
    assert_eq!(synced.cursor.collections["calendar:primary"], "fresh");
}

#[test]
fn manifests_follow_the_spec() {
    for provider in [GOOGLE, MICROSOFT] {
        let m = manifest(provider);
        assert_eq!((m.id.as_str(), m.rung), (provider.id, 1));
        assert_eq!(m.access.secrets, ["oauth"]);
        assert_eq!(m.kinds, ["calendar.event", "contact.card"]);
        assert!(!m.access.network.is_empty());
        assert!(
            m.access
                .network
                .iter()
                .all(|h| !h.contains('/') && !h.contains('*'))
        );
    }
}
