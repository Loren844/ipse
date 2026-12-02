//! The Microsoft connector on recorded Graph answers: pages, delta links, removals.

use super::*;
use crate::connectors::cloud::http::recorded::Recorded;

const NOW: &str = "2026-12-02T12:00:00Z";
const VIEW: &str = "https://graph.microsoft.com/v1.0/me/calendars/AAMk%3D/calendarView/delta?startDateTime=2025-12-01T12:00:00Z&endDateTime=2027-03-03T12:00:00Z";

fn calendar() -> Found {
    Found {
        url: "calendar:AAMk=".into(),
        kind: Kind::Calendar,
        name: "Calendar".into(),
    }
}

fn now() -> Timestamp {
    NOW.parse().unwrap()
}

#[test]
fn calendars_and_contact_folders_are_listed() {
    let api = Recorded::default()
        .answer(
            "https://graph.microsoft.com/v1.0/me/calendars?$select=id,name&$top=100",
            200,
            r#"{"value":[{"id":"AAMk=","name":"Calendar"}],
               "@odata.nextLink":"https://graph.microsoft.com/v1.0/me/calendars?$skip=1"}"#,
        )
        .answer(
            "https://graph.microsoft.com/v1.0/me/calendars?$skip=1",
            200,
            r#"{"value":[{"id":"AAMl=","name":"Anniversaires"}]}"#,
        )
        .answer(
            "https://graph.microsoft.com/v1.0/me/contactFolders?$select=id,displayName&$top=100",
            200,
            r#"{"value":[{"id":"F1","displayName":"Travail"}]}"#,
        );
    let found = list(&api).unwrap();
    let ids: Vec<&str> = found.iter().map(|f| f.url.as_str()).collect();
    assert_eq!(
        ids,
        [
            "calendar:AAMk=",
            "calendar:AAMl=",
            "contacts:default",
            "contacts:F1"
        ]
    );
}

#[test]
fn a_whole_read_gives_occurrences_and_the_delta_link() {
    let api = Recorded::default()
        .answer(
            VIEW,
            200,
            r#"{"value":[
                {"id":"o1","uid":"040000008200E0","iCalUId":"0400-o1","type":"occurrence",
                 "subject":"Point équipe","isAllDay":false,
                 "start":{"dateTime":"2026-12-07T09:00:00.0000000","timeZone":"UTC"},
                 "end":{"dateTime":"2026-12-07T09:30:00.0000000","timeZone":"UTC"},
                 "originalStart":"2026-12-07T09:00:00Z",
                 "organizer":{"emailAddress":{"name":"Paul","address":"paul@example.org"}},
                 "attendees":[{"type":"required","status":{"response":"tentativelyAccepted"},
                               "emailAddress":{"name":"Inès","address":"ines@example.org"}},
                              {"type":"resource","status":{"response":"accepted"},
                               "emailAddress":{"name":"Salle","address":"salle@example.org"}}],
                 "body":{"contentType":"text","content":"Ordre du jour\nbudget"}},
                {"@removed":{"reason":"deleted"},"id":"gone"}
              ],
              "@odata.nextLink":"https://graph.microsoft.com/v1.0/me/calendars/AAMk%3D/calendarView/delta?$skiptoken=2"}"#,
        )
        .answer(
            "https://graph.microsoft.com/v1.0/me/calendars/AAMk%3D/calendarView/delta?$skiptoken=2",
            200,
            r#"{"value":[
                {"id":"x1","uid":"040000008200E0","type":"exception","subject":"Point équipe (déplacé)",
                 "isAllDay":true,"isCancelled":true,
                 "start":{"dateTime":"2026-12-15T00:00:00.0000000","timeZone":"UTC"},
                 "end":{"dateTime":"2026-12-16T00:00:00.0000000","timeZone":"UTC"},
                 "originalStart":"2026-12-13T23:00:00Z"},
                {"id":"s1","iCalUId":"0400-s1","type":"singleInstance","subject":"Dentiste",
                 "start":{"dateTime":"2026-12-10T14:00:00.0000000","timeZone":"UTC"},
                 "end":{"dateTime":"2026-12-10T14:30:00.0000000","timeZone":"UTC"}}
              ],
              "@odata.deltaLink":"https://graph.microsoft.com/v1.0/me/calendars/AAMk%3D/calendarView/delta?$deltatoken=d1"}"#,
        );
    let delta = read(&api, &calendar(), None, now()).unwrap();
    assert!(!delta.whole);
    assert_eq!(
        delta.token.as_deref(),
        Some(
            "https://graph.microsoft.com/v1.0/me/calendars/AAMk%3D/calendarView/delta?$deltatoken=d1"
        )
    );
    assert_eq!(delta.items.len(), 3);
    let first = &delta.items[0];
    assert!(first.contains("UID:040000008200E0\r\n"));
    assert!(first.contains("DTSTART:20261207T090000Z\r\n"));
    assert!(first.contains("RECURRENCE-ID:20261207T090000Z\r\n"));
    assert!(first.contains("PARTSTAT=TENTATIVE:mailto:ines@example.org"));
    assert!(!first.contains("salle@"));
    assert!(first.contains("DESCRIPTION:Ordre du jour\\nbudget\r\n"));
    let moved = &delta.items[1];
    // Midnight in Paris, given in UTC: the day is the 14th.
    assert!(moved.contains("RECURRENCE-ID;VALUE=DATE:20261214\r\n"));
    assert!(moved.contains("DTSTART;VALUE=DATE:20261215\r\n"));
    assert!(moved.contains("STATUS:CANCELLED\r\n"));
    let single = &delta.items[2];
    assert!(single.contains("UID:0400-s1\r\n"));
    assert!(!single.contains("RECURRENCE-ID"));
}

#[test]
fn the_delta_link_gives_what_changed() {
    let link =
        "https://graph.microsoft.com/v1.0/me/calendars/AAMk%3D/calendarView/delta?$deltatoken=d1";
    let api = Recorded::default().answer(
        link,
        200,
        r#"{"value":[{"id":"s1","iCalUId":"0400-s1","type":"singleInstance","subject":"Dentiste",
            "start":{"dateTime":"2026-12-10T15:00:00.0000000","timeZone":"UTC"}}],
           "@odata.deltaLink":"https://graph.microsoft.com/v1.0/me/calendars/AAMk%3D/calendarView/delta?$deltatoken=d2"}"#,
    );
    let delta = read(&api, &calendar(), Some(link), now()).unwrap();
    assert!(!delta.whole);
    assert_eq!(delta.items.len(), 1);
    assert!(delta.token.unwrap().ends_with("d2"));
}

#[test]
fn a_removal_or_a_lost_link_reads_everything_again() {
    let link = "https://graph.microsoft.com/v1.0/me/contacts/delta?$deltatoken=c1";
    let contacts = Found {
        url: DEFAULT_CONTACTS.into(),
        kind: Kind::Contacts,
        name: "Contacts".into(),
    };
    let removed = Recorded::default().answer(
        link,
        200,
        r#"{"value":[{"id":"c9","@removed":{"reason":"deleted"}}],"@odata.deltaLink":"x"}"#,
    );
    assert!(read(&removed, &contacts, Some(link), now()).unwrap().whole);
    let lost = Recorded::default().answer(link, 410, r#"{"error":{"code":"syncStateNotFound"}}"#);
    assert!(read(&lost, &contacts, Some(link), now()).unwrap().whole);
}

#[test]
fn contacts_become_vcards() {
    let url = format!(
        "https://graph.microsoft.com/v1.0/me/contactFolders/F1/contacts/delta?$select={CONTACT_FIELDS}"
    );
    let api = Recorded::default().answer(
        &url,
        200,
        r#"{"value":[{"id":"AAMkC1","displayName":"Paul Durand","givenName":"Paul","surname":"Durand",
            "emailAddresses":[{"name":"Paul","address":"paul@example.org"}],
            "mobilePhone":"+33 6 98 76 54 32","businessPhones":["+33 4 72 00 00 00"],"homePhones":[],
            "homeAddress":{"street":"8 quai Saint-Vincent","city":"Lyon","postalCode":"69001","countryOrRegion":"France"},
            "businessAddress":{},"birthday":"1988-03-02T11:59:00Z","companyName":"Durand & fils","jobTitle":"Menuisier"}],
           "@odata.deltaLink":"https://graph.microsoft.com/v1.0/me/contactFolders/F1/contacts/delta?$deltatoken=c1"}"#,
    );
    let folder = Found {
        url: "contacts:F1".into(),
        kind: Kind::Contacts,
        name: "Travail".into(),
    };
    let delta = read(&api, &folder, None, now()).unwrap();
    let card = &delta.items[0];
    assert!(card.contains("UID:AAMkC1\r\n"));
    assert!(card.contains("N:Durand;Paul;;;\r\n"));
    assert!(card.contains("TEL:+33 6 98 76 54 32\r\n"));
    assert!(card.contains("TEL:+33 4 72 00 00 00\r\n"));
    assert!(card.contains("ADR:;;8 quai Saint-Vincent;Lyon;;69001;France\r\n"));
    assert_eq!(card.matches("ADR").count(), 1);
    assert!(card.contains("BDAY:1988-03-02\r\n"));
    let (records, skipped) =
        crate::connectors::contacts::records(card, None, jiff::Timestamp::UNIX_EPOCH).unwrap();
    assert_eq!((records.len(), skipped), (1, 0));
}
