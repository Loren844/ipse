//! Events and contacts from the providers' APIs written as iCalendar (RFC 5545) and
//! vCard (RFC 6350), so that they are read by the same code as a file or a CalDAV
//! server: the same records, the same ids, found again rather than doubled
//! (decision 0011).

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};

/// When an event starts or ends, as the API gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stamp {
    /// A whole day.
    Day(Date),
    /// An instant, written in UTC.
    Utc(Timestamp),
    /// A local time in an IANA time zone, kept so that a repeating event keeps its
    /// local time across daylight saving changes.
    Local { zone: String, at: DateTime },
}

impl Stamp {
    /// `2026-11-14` as a whole day; an RFC 3339 instant in UTC, or in `zone` when it is
    /// a time zone Ipse knows.
    pub(crate) fn read(
        date: Option<&str>,
        date_time: Option<&str>,
        zone: Option<&str>,
    ) -> Option<Self> {
        if let Some(date) = date {
            return date.get(..10)?.parse().ok().map(Stamp::Day);
        }
        let text = date_time?;
        let at: Timestamp = match text.parse() {
            Ok(at) => at,
            // Microsoft writes UTC times without their `Z`: `2026-11-14T19:00:00.0000000`.
            Err(_) => text
                .parse::<DateTime>()
                .ok()?
                .to_zoned_datetime(jiff::tz::TimeZone::UTC)
                .ok()?
                .timestamp(),
        };
        match zone.filter(|z| *z != "UTC") {
            Some(zone) => match jiff::tz::TimeZone::get(zone) {
                Ok(tz) => Some(Stamp::Local {
                    zone: zone.to_owned(),
                    at: at.to_zoned_datetime(tz).datetime(),
                }),
                Err(_) => Some(Stamp::Utc(at)),
            },
            None => Some(Stamp::Utc(at)),
        }
    }
}

/// One `VEVENT`, in its own `VCALENDAR`.
pub(crate) struct Event(String);

impl Event {
    pub(crate) fn new(uid: &str) -> Self {
        let mut out = String::with_capacity(512);
        out.push_str("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Ipse//EN\r\nBEGIN:VEVENT\r\n");
        let mut event = Self(out);
        event.text("UID", uid);
        event
    }

    /// A text property, escaped; left out when empty.
    pub(crate) fn text(&mut self, name: &str, value: &str) {
        text(&mut self.0, name, value);
    }

    /// A line the API gave as iCalendar (`RRULE:…`, `EXDATE;TZID=…:…`).
    pub(crate) fn line(&mut self, line: &str) {
        let line = line.trim();
        if !line.is_empty() && !line.contains(['\r', '\n']) {
            self.0.push_str(line);
            self.0.push_str("\r\n");
        }
    }

    /// `DTSTART`, `DTEND` or `RECURRENCE-ID`.
    pub(crate) fn stamp(&mut self, name: &str, stamp: &Stamp) {
        let out = &mut self.0;
        out.push_str(name);
        match stamp {
            Stamp::Day(day) => {
                out.push_str(";VALUE=DATE:");
                out.push_str(&day.strftime("%Y%m%d").to_string());
            }
            Stamp::Utc(at) => {
                out.push(':');
                out.push_str(&at.strftime("%Y%m%dT%H%M%SZ").to_string());
            }
            Stamp::Local { zone, at } => {
                out.push_str(";TZID=");
                out.push_str(zone);
                out.push(':');
                out.push_str(&at.strftime("%Y%m%dT%H%M%S").to_string());
            }
        }
        out.push_str("\r\n");
    }

    /// `ORGANIZER` or `ATTENDEE`, with the person's name and answer.
    pub(crate) fn person(
        &mut self,
        name: &str,
        email: &str,
        cn: Option<&str>,
        partstat: Option<&str>,
    ) {
        let email = email.trim();
        if email.is_empty() || email.contains(['\r', '\n', ':', ';']) {
            return;
        }
        let out = &mut self.0;
        out.push_str(name);
        if let Some(cn) = cn.map(str::trim).filter(|c| !c.is_empty()) {
            out.push_str(";CN=\"");
            out.extend(cn.chars().filter(|c| !matches!(c, '"' | '\r' | '\n')));
            out.push('"');
        }
        if let Some(partstat) = partstat {
            out.push_str(";PARTSTAT=");
            out.push_str(partstat);
        }
        out.push_str(":mailto:");
        out.push_str(email);
        out.push_str("\r\n");
    }

    pub(crate) fn finish(mut self) -> String {
        self.0.push_str("END:VEVENT\r\nEND:VCALENDAR\r\n");
        self.0
    }
}

/// One vCard.
pub(crate) struct Card(String);

impl Card {
    pub(crate) fn new(uid: &str) -> Self {
        let mut out = String::with_capacity(512);
        out.push_str("BEGIN:VCARD\r\nVERSION:3.0\r\n");
        let mut card = Self(out);
        card.text("UID", uid);
        card
    }

    /// A text property, escaped; left out when empty.
    pub(crate) fn text(&mut self, name: &str, value: &str) {
        text(&mut self.0, name, value);
    }

    /// A structured property (`N`, `ADR`): each part escaped; left out when all are
    /// empty.
    pub(crate) fn parts(&mut self, name: &str, parts: &[&str]) {
        if parts.iter().all(|p| p.trim().is_empty()) {
            return;
        }
        self.0.push_str(name);
        self.0.push(':');
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                self.0.push(';');
            }
            escape_into(&mut self.0, part.trim());
        }
        self.0.push_str("\r\n");
    }

    pub(crate) fn finish(mut self) -> String {
        self.0.push_str("END:VCARD\r\n");
        self.0
    }
}

fn text(out: &mut String, name: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    out.push_str(name);
    out.push(':');
    escape_into(out, value);
    out.push_str("\r\n");
}

/// A text value as iCalendar and vCard write it: `\`, `;`, `,` and new lines escaped.
fn escape_into(out: &mut String, value: &str) {
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str(r"\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_as_the_apis_give_them() {
        assert_eq!(
            Stamp::read(Some("2026-11-14"), None, None),
            Some(Stamp::Day("2026-11-14".parse().unwrap()))
        );
        assert_eq!(
            Stamp::read(
                None,
                Some("2026-11-14T20:00:00+01:00"),
                Some("Europe/Paris")
            ),
            Some(Stamp::Local {
                zone: "Europe/Paris".into(),
                at: "2026-11-14T20:00:00".parse().unwrap()
            })
        );
        assert_eq!(
            Stamp::read(None, Some("2026-11-14T19:00:00.0000000"), Some("UTC")),
            Some(Stamp::Utc("2026-11-14T19:00:00Z".parse().unwrap()))
        );
        assert_eq!(
            Stamp::read(None, Some("2026-11-14T19:00:00Z"), Some("Not/AZone")),
            Some(Stamp::Utc("2026-11-14T19:00:00Z".parse().unwrap()))
        );
        assert_eq!(Stamp::read(None, Some("soon"), None), None);
    }

    #[test]
    fn values_are_escaped() {
        let mut event = Event::new("a,b");
        event.text("SUMMARY", "Dîner; vin, fromage\r\nà 20h");
        event.person(
            "ATTENDEE",
            "ines@example.org",
            Some("Inès \"I\" M."),
            Some("ACCEPTED"),
        );
        event.person("ATTENDEE", "x:y", None, None);
        let text = event.finish();
        assert!(text.contains("UID:a\\,b\r\n"));
        assert!(text.contains("SUMMARY:Dîner\\; vin\\, fromage\\nà 20h\r\n"));
        assert!(
            text.contains(
                "ATTENDEE;CN=\"Inès I M.\";PARTSTAT=ACCEPTED:mailto:ines@example.org\r\n"
            )
        );
        assert!(!text.contains("x:y"));
        let mut card = Card::new("people/c1");
        card.parts("N", &["Martin", "Inès", "", "", ""]);
        card.parts("ADR", &["", "", "", "", "", "", ""]);
        let text = card.finish();
        assert!(text.contains("N:Martin;Inès;;;\r\n"));
        assert!(!text.contains("ADR"));
    }
}
