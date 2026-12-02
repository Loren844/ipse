//! The Google connector on recorded API answers: pages, sync tokens, removals.

use super::*;
use crate::connectors::cloud::http::recorded::Recorded;

const EVENTS: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events?maxResults=2500&singleEvents=false";
const PEOPLE_URL: &str = "https://people.googleapis.com/v1/people/me/connections?personFields=names,nicknames,emailAddresses,phoneNumbers,addresses,birthdays,organizations,biographies&pageSize=1000&requestSyncToken=true";

fn calendar() -> Found {
    Found {
        url: "calendar:primary".into(),
        kind: Kind::Calendar,
        name: "Inès".into(),
    }
}

fn contacts() -> Found {
    Found {
        url: CONTACTS.into(),
        kind: Kind::Contacts,
        name: "Contacts".into(),
    }
}

#[test]
fn calendars_are_listed_page_after_page() {
    let api = Recorded::default()
        .answer(
            "https://www.googleapis.com/calendar/v3/users/me/calendarList?maxResults=250",
            200,
            r#"{"items":[{"id":"primary","summary":"ines@example.org","summaryOverride":"Perso"}],"nextPageToken":"p2"}"#,
        )
        .answer(
            "https://www.googleapis.com/calendar/v3/users/me/calendarList?maxResults=250&pageToken=p2",
            200,
            r#"{"items":[{"id":"fr.french#holiday@group.v.calendar.google.com","summary":"Jours fériés"}]}"#,
        );
    let found = list(&api).unwrap();
    let names: Vec<&str> = found.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Perso", "Jours fériés", "Contacts"]);
    assert_eq!(
        found[1].url,
        "calendar:fr.french#holiday@group.v.calendar.google.com"
    );
    assert_eq!(found[2].kind, Kind::Contacts);
}

#[test]
fn a_whole_read_gives_events_and_the_sync_token() {
    let api = Recorded::default()
        .answer(
            EVENTS,
            200,
            r#"{"items":[
                {"id":"e1","iCalUID":"e1@google.com","status":"confirmed","summary":"Dîner, chez Paul",
                 "start":{"dateTime":"2026-11-14T20:00:00+01:00","timeZone":"Europe/Paris"},
                 "end":{"dateTime":"2026-11-14T23:00:00+01:00","timeZone":"Europe/Paris"},
                 "organizer":{"email":"paul@example.org","displayName":"Paul"},
                 "attendees":[{"email":"ines@example.org","responseStatus":"accepted","self":true},
                              {"email":"salle@resource.calendar.google.com","resource":true}]}
            ],"nextPageToken":"p2"}"#,
        )
        .answer(
            &format!("{EVENTS}&pageToken=p2"),
            200,
            r#"{"items":[
                {"id":"r1","iCalUID":"r1@google.com","status":"confirmed","summary":"Piscine",
                 "start":{"dateTime":"2026-11-02T18:00:00+01:00","timeZone":"Europe/Paris"},
                 "end":{"dateTime":"2026-11-02T19:00:00+01:00","timeZone":"Europe/Paris"},
                 "recurrence":["RRULE:FREQ=WEEKLY;BYDAY=MO"]},
                {"id":"r1_20261109T170000Z","iCalUID":"r1@google.com","status":"cancelled","recurringEventId":"r1",
                 "originalStartTime":{"dateTime":"2026-11-09T18:00:00+01:00","timeZone":"Europe/Paris"}},
                {"id":"d1","iCalUID":"d1@google.com","status":"confirmed","summary":"Anniversaire",
                 "start":{"date":"2026-11-20"},"end":{"date":"2026-11-21"}}
            ],"nextSyncToken":"sync-1"}"#,
        );
    let delta = read(&api, &calendar(), None).unwrap();
    assert!(!delta.whole);
    assert_eq!(delta.token.as_deref(), Some("sync-1"));
    assert_eq!(delta.items.len(), 4);
    let dinner = &delta.items[0];
    assert!(dinner.contains("UID:e1@google.com\r\n"));
    assert!(dinner.contains("DTSTART;TZID=Europe/Paris:20261114T200000\r\n"));
    assert!(dinner.contains("SUMMARY:Dîner\\, chez Paul\r\n"));
    assert!(dinner.contains("ORGANIZER;CN=\"Paul\":mailto:paul@example.org\r\n"));
    assert!(dinner.contains("PARTSTAT=ACCEPTED:mailto:ines@example.org"));
    assert!(!dinner.contains("resource.calendar"));
    assert!(delta.items[1].contains("RRULE:FREQ=WEEKLY;BYDAY=MO\r\n"));
    let cancelled = &delta.items[2];
    assert!(cancelled.contains("RECURRENCE-ID;TZID=Europe/Paris:20261109T180000\r\n"));
    assert!(cancelled.contains("STATUS:CANCELLED\r\n"));
    assert!(delta.items[3].contains("DTSTART;VALUE=DATE:20261120\r\n"));
}

#[test]
fn what_changed_is_read_with_the_token() {
    let url = format!("{EVENTS}&syncToken=sync-1");
    let api = Recorded::default().answer(
        &url,
        200,
        r#"{"items":[{"id":"e1","iCalUID":"e1@google.com","status":"confirmed","summary":"Dîner",
            "start":{"dateTime":"2026-11-14T21:00:00+01:00","timeZone":"Europe/Paris"}}],
           "nextSyncToken":"sync-2"}"#,
    );
    let delta = read(&api, &calendar(), Some("sync-1")).unwrap();
    assert!(!delta.whole);
    assert_eq!(delta.token.as_deref(), Some("sync-2"));
    assert_eq!(delta.items.len(), 1);
}

#[test]
fn a_removed_event_or_a_changed_series_reads_everything_again() {
    let url = format!("{EVENTS}&syncToken=sync-1");
    let removed = Recorded::default().answer(
        &url,
        200,
        r#"{"items":[{"id":"e1","status":"cancelled"}],"nextSyncToken":"sync-2"}"#,
    );
    assert!(read(&removed, &calendar(), Some("sync-1")).unwrap().whole);
    let series = Recorded::default().answer(
        &url,
        200,
        r#"{"items":[{"id":"r1","iCalUID":"r1@google.com","status":"confirmed",
            "start":{"date":"2026-11-02"},"recurrence":["RRULE:FREQ=DAILY"]}],"nextSyncToken":"sync-2"}"#,
    );
    assert!(read(&series, &calendar(), Some("sync-1")).unwrap().whole);
    let expired = Recorded::default().answer(&url, 410, r#"{"error":{"code":410}}"#);
    assert!(read(&expired, &calendar(), Some("sync-1")).unwrap().whole);
}

#[test]
fn contacts_become_vcards() {
    let api = Recorded::default().answer(
        PEOPLE_URL,
        200,
        r#"{"connections":[{"resourceName":"people/c1",
            "names":[{"displayName":"Inès Martin","familyName":"Martin","givenName":"Inès"}],
            "emailAddresses":[{"value":"ines@example.org"}],
            "phoneNumbers":[{"value":"+33 6 12 34 56 78"}],
            "addresses":[{"streetAddress":"3 rue des Lilas","city":"Lyon","postalCode":"69001","country":"France"}],
            "birthdays":[{"date":{"month":5,"day":17}}],
            "organizations":[{"name":"Atelier; Bois","title":"Ébéniste"}]}],
           "nextSyncToken":"people-1","totalPeople":1}"#,
    );
    let delta = read(&api, &contacts(), None).unwrap();
    assert_eq!(delta.token.as_deref(), Some("people-1"));
    let card = &delta.items[0];
    assert!(card.contains("UID:people/c1\r\n"));
    assert!(card.contains("N:Martin;Inès;;;\r\n"));
    assert!(card.contains("ADR:;;3 rue des Lilas;Lyon;;69001;France\r\n"));
    assert!(card.contains("BDAY:--0517\r\n"));
    assert!(card.contains("ORG:Atelier\\; Bois\r\n"));
    let (records, skipped) =
        crate::connectors::contacts::records(card, None, jiff::Timestamp::UNIX_EPOCH).unwrap();
    assert_eq!((records.len(), skipped), (1, 0));
    assert_eq!(records[0].external_id.as_deref(), Some("people/c1"));
}

#[test]
fn a_removed_contact_or_an_old_token_reads_everything_again() {
    let url = format!("{PEOPLE_URL}&syncToken=people-1");
    let removed = Recorded::default().answer(
        &url,
        200,
        r#"{"connections":[{"resourceName":"people/c1","metadata":{"deleted":true}}],"nextSyncToken":"people-2"}"#,
    );
    assert!(read(&removed, &contacts(), Some("people-1")).unwrap().whole);
    let expired = Recorded::default().answer(
        &url,
        400,
        r#"{"error":{"code":400,"status":"FAILED_PRECONDITION"}}"#,
    );
    assert!(read(&expired, &contacts(), Some("people-1")).unwrap().whole);
    let nothing = Recorded::default().answer(&url, 200, r#"{"nextSyncToken":"people-2"}"#);
    let delta = read(&nothing, &contacts(), Some("people-1")).unwrap();
    assert!(!delta.whole && delta.items.is_empty());
    assert_eq!(delta.token.as_deref(), Some("people-2"));
}
