//! Microsoft 365 and Outlook.com: the calendars and contact folders of the account
//! (Microsoft Graph), read as iCalendar events and vCards.
//!
//! Graph gives what changed only for a window of days (`calendarView/delta`): the
//! connector follows the same window as the calendar code, one year back to 90 days
//! ahead, and moves it at the first session of each day, when everything is read
//! again. Each occurrence of a repeating event comes on its own, with the series'
//! `uid` and its original start, so that it gets the same id as from a file.

use jiff::{SignedDuration, Timestamp};
use serde_json::Value;

use super::compose::{Card, Event, Stamp};
use super::http::{Api, Failure};
use super::oauth::encode;
use super::{Delta, MAX_PAGES};
use crate::connectors::dav::{Found, Kind};

const NAME: &str = "Microsoft";
const GRAPH: &str = "https://graph.microsoft.com/v1.0/";

/// The default contact folder, which Graph does not list among the folders.
const DEFAULT_CONTACTS: &str = "contacts:default";

const CONTACT_FIELDS: &str = "displayName,givenName,surname,middleName,title,generation,nickName,emailAddresses,mobilePhone,homePhones,businessPhones,homeAddress,businessAddress,otherAddress,birthday,companyName,jobTitle,personalNotes";

/// Pages of 200, and descriptions as plain text.
const PREFER: (&str, &str) = (
    "Prefer",
    "odata.maxpagesize=200, outlook.body-content-type=\"text\"",
);

/// The calendars and contact folders of the account.
pub(crate) fn list(api: &dyn Api) -> Result<Vec<Found>, Failure> {
    let mut found = Vec::new();
    for item in all(
        api,
        &format!("{GRAPH}me/calendars?$select=id,name&$top=100"),
    )? {
        let Some(id) = text(&item, "id") else {
            continue;
        };
        found.push(Found {
            url: format!("calendar:{id}"),
            kind: Kind::Calendar,
            name: text(&item, "name").unwrap_or(id).to_owned(),
        });
    }
    found.push(Found {
        url: DEFAULT_CONTACTS.to_owned(),
        kind: Kind::Contacts,
        name: "Contacts".to_owned(),
    });
    for item in all(
        api,
        &format!("{GRAPH}me/contactFolders?$select=id,displayName&$top=100"),
    )? {
        let Some(id) = text(&item, "id") else {
            continue;
        };
        found.push(Found {
            url: format!("contacts:{id}"),
            kind: Kind::Contacts,
            name: text(&item, "displayName").unwrap_or(id).to_owned(),
        });
    }
    Ok(found)
}

/// Every item of a list, page after page.
fn all(api: &dyn Api, first: &str) -> Result<Vec<Value>, Failure> {
    let mut out = Vec::new();
    let mut url = first.to_owned();
    for _ in 0..MAX_PAGES {
        let answer = api.get(&url, &[])?;
        if !answer.ok() {
            return Err(Failure::unreadable(NAME));
        }
        out.extend(items(&answer.body, "value").cloned());
        match text(&answer.body, "@odata.nextLink") {
            Some(next) => next.clone_into(&mut url),
            None => break,
        }
    }
    Ok(out)
}

/// What the collection holds (`token` is `None`), or what changed since `token`, the
/// `deltaLink` of the last session.
pub(crate) fn read(
    api: &dyn Api,
    found: &Found,
    token: Option<&str>,
    now: Timestamp,
) -> Result<Delta, Failure> {
    let first = match (token, found.kind) {
        (Some(link), _) => link.to_owned(),
        (None, Kind::Calendar) => {
            let id = found.url.strip_prefix("calendar:").unwrap_or(&found.url);
            let from = now
                .checked_sub(SignedDuration::from_hours(366 * 24))
                .unwrap_or(now);
            let to = now
                .checked_add(SignedDuration::from_hours(91 * 24))
                .unwrap_or(now);
            format!(
                "{GRAPH}me/calendars/{}/calendarView/delta?startDateTime={}&endDateTime={}",
                encode(id),
                from.strftime("%Y-%m-%dT%H:%M:%SZ"),
                to.strftime("%Y-%m-%dT%H:%M:%SZ"),
            )
        }
        (None, Kind::Contacts) if found.url == DEFAULT_CONTACTS => {
            format!("{GRAPH}me/contacts/delta?$select={CONTACT_FIELDS}")
        }
        (None, Kind::Contacts) => {
            let id = found.url.strip_prefix("contacts:").unwrap_or(&found.url);
            format!(
                "{GRAPH}me/contactFolders/{}/contacts/delta?$select={CONTACT_FIELDS}",
                encode(id)
            )
        }
    };
    let mut delta = Delta::default();
    let mut url = first;
    for _ in 0..MAX_PAGES {
        let answer = api.get(&url, &[PREFER])?;
        // A delta link Graph no longer knows (`410`, `syncStateNotFound`): everything is
        // read again.
        if token.is_some() && matches!(answer.status, 400 | 404 | 410) {
            return Ok(Delta::whole());
        }
        if !answer.ok() {
            return Err(Failure::unreadable(NAME));
        }
        for item in items(&answer.body, "value") {
            if item.get("@removed").is_some() {
                // Removed, or moved out of the window: read with everything else.
                if token.is_some() {
                    return Ok(Delta::whole());
                }
                continue;
            }
            delta.items.extend(match found.kind {
                Kind::Calendar => event(item),
                Kind::Contacts => card(item),
            });
        }
        if let Some(next) = text(&answer.body, "@odata.nextLink") {
            next.clone_into(&mut url);
            continue;
        }
        delta.token = text(&answer.body, "@odata.deltaLink").map(str::to_owned);
        break;
    }
    Ok(delta)
}

/// One event, or one occurrence of a repeating event, as iCalendar.
fn event(item: &Value) -> Option<String> {
    let uid = text(item, "uid")
        .or_else(|| text(item, "iCalUId"))
        .or_else(|| text(item, "id"))?;
    let all_day = item.get("isAllDay").and_then(Value::as_bool) == Some(true);
    let stamp = |key: &str| {
        let at = item.get(key)?;
        let date_time = text(at, "dateTime");
        if all_day {
            Stamp::read(date_time, None, None)
        } else {
            Stamp::read(None, date_time, text(at, "timeZone"))
        }
    };
    let start = stamp("start")?;
    let mut event = Event::new(uid);
    event.stamp("DTSTART", &start);
    if let Some(end) = stamp("end") {
        event.stamp("DTEND", &end);
    }
    let kind = text(item, "type");
    if matches!(kind, Some("occurrence" | "exception")) {
        let original = text(item, "originalStart").and_then(|t| t.parse::<Timestamp>().ok());
        let id = match (all_day, original) {
            (false, Some(at)) => Stamp::Utc(at),
            // A whole day's original start is its midnight in some time zone, given
            // in UTC: the nearest midnight in UTC is that day.
            (true, Some(at)) if kind == Some("exception") => {
                let noon_after = at.checked_add(SignedDuration::from_hours(12)).unwrap_or(at);
                Stamp::Day(noon_after.to_zoned_datetime(jiff::tz::TimeZone::UTC).date())
            }
            _ => start.clone(),
        };
        event.stamp("RECURRENCE-ID", &id);
    }
    event.text("SUMMARY", text(item, "subject").unwrap_or_default());
    if let Some(location) = item.get("location") {
        event.text(
            "LOCATION",
            text(location, "displayName").unwrap_or_default(),
        );
    }
    let body = item
        .get("body")
        .filter(|b| text(b, "contentType") == Some("text"))
        .and_then(|b| text(b, "content"))
        .or_else(|| text(item, "bodyPreview"));
    event.text("DESCRIPTION", body.unwrap_or_default());
    if item.get("isCancelled").and_then(Value::as_bool) == Some(true) {
        event.text("STATUS", "CANCELLED");
    }
    if let Some(address) = item.get("organizer").and_then(|o| o.get("emailAddress")) {
        event.person(
            "ORGANIZER",
            text(address, "address").unwrap_or_default(),
            text(address, "name"),
            None,
        );
    }
    for attendee in items(item, "attendees") {
        if text(attendee, "type") == Some("resource") {
            continue;
        }
        let partstat = match attendee.get("status").and_then(|s| text(s, "response")) {
            Some("accepted" | "organizer") => "ACCEPTED",
            Some("declined") => "DECLINED",
            Some("tentativelyAccepted") => "TENTATIVE",
            _ => "NEEDS-ACTION",
        };
        if let Some(address) = attendee.get("emailAddress") {
            event.person(
                "ATTENDEE",
                text(address, "address").unwrap_or_default(),
                text(address, "name"),
                Some(partstat),
            );
        }
    }
    Some(event.finish())
}

/// One contact as a vCard.
fn card(item: &Value) -> Option<String> {
    let part = |key: &str| text(item, key).unwrap_or_default();
    let mut card = Card::new(text(item, "id")?);
    card.text("FN", part("displayName"));
    card.parts(
        "N",
        &[
            part("surname"),
            part("givenName"),
            part("middleName"),
            part("title"),
            part("generation"),
        ],
    );
    card.text("NICKNAME", part("nickName"));
    for email in items(item, "emailAddresses") {
        card.text("EMAIL", text(email, "address").unwrap_or_default());
    }
    card.text("TEL", part("mobilePhone"));
    for phone in items(item, "homePhones").chain(items(item, "businessPhones")) {
        card.text("TEL", phone.as_str().unwrap_or_default());
    }
    for key in ["homeAddress", "businessAddress", "otherAddress"] {
        if let Some(address) = item.get(key) {
            let part = |key: &str| text(address, key).unwrap_or_default();
            card.parts(
                "ADR",
                &[
                    "",
                    "",
                    part("street"),
                    part("city"),
                    part("state"),
                    part("postalCode"),
                    part("countryOrRegion"),
                ],
            );
        }
    }
    if let Some(birthday) = text(item, "birthday").and_then(|b| b.get(..10)) {
        card.text("BDAY", birthday);
    }
    card.text("ORG", part("companyName"));
    card.text("TITLE", part("jobTitle"));
    card.text("NOTE", part("personalNotes"));
    Some(card.finish())
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
}

fn items<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

#[cfg(test)]
mod tests;
