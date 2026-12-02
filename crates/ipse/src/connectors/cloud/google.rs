//! Google: the calendars of the account (Calendar API v3) and its contacts (People
//! API), read as iCalendar events and vCards.
//!
//! Events are listed as Google keeps them (`singleEvents=false`): a repeating event
//! once, with its rule, and each occurrence moved or cancelled on its own, so that the
//! calendar code expands them as it does a file. A `syncToken` gives what changed
//! since the last session.

use serde_json::Value;

use super::compose::{Card, Event, Stamp};
use super::http::{Api, Failure};
use super::oauth::encode;
use super::{Delta, MAX_PAGES};
use crate::connectors::dav::{Found, Kind};

const NAME: &str = "Google";
const CALENDAR: &str = "https://www.googleapis.com/calendar/v3/";
const PEOPLE: &str = "https://people.googleapis.com/v1/people/me/connections";
const PERSON_FIELDS: &str =
    "names,nicknames,emailAddresses,phoneNumbers,addresses,birthdays,organizations,biographies";

/// The address book: Google has one, the person's contacts.
const CONTACTS: &str = "contacts:me";

/// The calendars of the account, and its address book.
pub(crate) fn list(api: &dyn Api) -> Result<Vec<Found>, Failure> {
    let mut found = Vec::new();
    let mut page: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut url = format!("{CALENDAR}users/me/calendarList?maxResults=250");
        if let Some(page) = &page {
            url.push_str("&pageToken=");
            url.push_str(&encode(page));
        }
        let answer = api.get(&url, &[])?;
        if !answer.ok() {
            return Err(Failure::unreadable(NAME));
        }
        for item in items(&answer.body, "items") {
            let Some(id) = text(item, "id") else { continue };
            let name = text(item, "summaryOverride")
                .or_else(|| text(item, "summary"))
                .unwrap_or(id);
            found.push(Found {
                url: format!("calendar:{id}"),
                kind: Kind::Calendar,
                name: name.to_owned(),
            });
        }
        page = text(&answer.body, "nextPageToken").map(str::to_owned);
        if page.is_none() {
            break;
        }
    }
    found.push(Found {
        url: CONTACTS.to_owned(),
        kind: Kind::Contacts,
        name: "Contacts".to_owned(),
    });
    Ok(found)
}

/// What the collection holds (`token` is `None`), or what changed since `token`.
pub(crate) fn read(api: &dyn Api, found: &Found, token: Option<&str>) -> Result<Delta, Failure> {
    match found.kind {
        Kind::Calendar => {
            let id = found.url.strip_prefix("calendar:").unwrap_or(&found.url);
            events(api, id, token)
        }
        Kind::Contacts => contacts(api, token),
    }
}

fn events(api: &dyn Api, calendar: &str, token: Option<&str>) -> Result<Delta, Failure> {
    let mut base = format!(
        "{CALENDAR}calendars/{}/events?maxResults=2500&singleEvents=false",
        encode(calendar)
    );
    if let Some(token) = token {
        base.push_str("&syncToken=");
        base.push_str(&encode(token));
    }
    let mut delta = Delta::default();
    let mut page: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let url = match &page {
            Some(page) => format!("{base}&pageToken={}", encode(page)),
            None => base.clone(),
        };
        let answer = api.get(&url, &[])?;
        if token.is_some() && answer.status == 410 {
            // The token is too old: everything is read again.
            return Ok(Delta::whole());
        }
        if !answer.ok() {
            return Err(Failure::unreadable(NAME));
        }
        for item in items(&answer.body, "items") {
            let cancelled = text(item, "status") == Some("cancelled");
            let occurrence = item.get("recurringEventId").is_some();
            // A removed event, or a changed repeating one, is read with everything
            // else, so that what is gone goes and the occurrences stay right.
            if token.is_some() && ((cancelled && !occurrence) || item.get("recurrence").is_some()) {
                return Ok(Delta::whole());
            }
            if cancelled && !occurrence {
                continue;
            }
            delta.items.extend(event(item));
        }
        delta.token = text(&answer.body, "nextSyncToken").map(str::to_owned);
        page = text(&answer.body, "nextPageToken").map(str::to_owned);
        if page.is_none() {
            break;
        }
    }
    Ok(delta)
}

/// One event as iCalendar.
fn event(item: &Value) -> Option<String> {
    let uid = text(item, "iCalUID").or_else(|| text(item, "id"))?;
    let stamp = |key: &str| {
        let at = item.get(key)?;
        Stamp::read(text(at, "date"), text(at, "dateTime"), text(at, "timeZone"))
    };
    let original = stamp("originalStartTime");
    let start = stamp("start").or_else(|| original.clone())?;
    let mut event = Event::new(uid);
    event.stamp("DTSTART", &start);
    if let Some(end) = stamp("end") {
        event.stamp("DTEND", &end);
    }
    if item.get("recurringEventId").is_some()
        && let Some(original) = &original
    {
        event.stamp("RECURRENCE-ID", original);
    }
    for line in items(item, "recurrence") {
        event.line(line.as_str().unwrap_or_default());
    }
    event.text("SUMMARY", text(item, "summary").unwrap_or_default());
    event.text("LOCATION", text(item, "location").unwrap_or_default());
    event.text("DESCRIPTION", text(item, "description").unwrap_or_default());
    if let Some(status) = text(item, "status") {
        event.text("STATUS", &status.to_ascii_uppercase());
    }
    if let Some(organizer) = item.get("organizer")
        && let Some(email) = text(organizer, "email")
    {
        event.person("ORGANIZER", email, text(organizer, "displayName"), None);
    }
    for attendee in items(item, "attendees") {
        if attendee.get("resource").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let partstat = match text(attendee, "responseStatus") {
            Some("accepted") => "ACCEPTED",
            Some("declined") => "DECLINED",
            Some("tentative") => "TENTATIVE",
            _ => "NEEDS-ACTION",
        };
        if let Some(email) = text(attendee, "email") {
            event.person(
                "ATTENDEE",
                email,
                text(attendee, "displayName"),
                Some(partstat),
            );
        }
    }
    Some(event.finish())
}

fn contacts(api: &dyn Api, token: Option<&str>) -> Result<Delta, Failure> {
    let mut base =
        format!("{PEOPLE}?personFields={PERSON_FIELDS}&pageSize=1000&requestSyncToken=true");
    if let Some(token) = token {
        base.push_str("&syncToken=");
        base.push_str(&encode(token));
    }
    let mut delta = Delta::default();
    let mut page: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let url = match &page {
            Some(page) => format!("{base}&pageToken={}", encode(page)),
            None => base.clone(),
        };
        let answer = api.get(&url, &[])?;
        // An expired token is refused with 400 (`FAILED_PRECONDITION`) or 410.
        if token.is_some() && matches!(answer.status, 400 | 410) {
            return Ok(Delta::whole());
        }
        if !answer.ok() {
            return Err(Failure::unreadable(NAME));
        }
        for person in items(&answer.body, "connections") {
            let deleted = person
                .get("metadata")
                .and_then(|m| m.get("deleted"))
                .and_then(Value::as_bool)
                == Some(true);
            if deleted {
                if token.is_some() {
                    return Ok(Delta::whole());
                }
                continue;
            }
            delta.items.extend(card(person));
        }
        delta.token = text(&answer.body, "nextSyncToken").map(str::to_owned);
        page = text(&answer.body, "nextPageToken").map(str::to_owned);
        if page.is_none() {
            break;
        }
    }
    Ok(delta)
}

/// One person as a vCard.
fn card(person: &Value) -> Option<String> {
    let mut card = Card::new(text(person, "resourceName")?);
    if let Some(name) = items(person, "names").next() {
        card.text("FN", text(name, "displayName").unwrap_or_default());
        card.parts(
            "N",
            &[
                text(name, "familyName").unwrap_or_default(),
                text(name, "givenName").unwrap_or_default(),
                text(name, "middleName").unwrap_or_default(),
                text(name, "honorificPrefix").unwrap_or_default(),
                text(name, "honorificSuffix").unwrap_or_default(),
            ],
        );
    }
    for nickname in items(person, "nicknames") {
        card.text("NICKNAME", text(nickname, "value").unwrap_or_default());
    }
    for email in items(person, "emailAddresses") {
        card.text("EMAIL", text(email, "value").unwrap_or_default());
    }
    for phone in items(person, "phoneNumbers") {
        card.text("TEL", text(phone, "value").unwrap_or_default());
    }
    for address in items(person, "addresses") {
        let part = |key: &str| text(address, key).unwrap_or_default();
        card.parts(
            "ADR",
            &[
                part("poBox"),
                part("extendedAddress"),
                part("streetAddress"),
                part("city"),
                part("region"),
                part("postalCode"),
                part("country"),
            ],
        );
    }
    if let Some(date) = items(person, "birthdays").find_map(|b| b.get("date")) {
        let number = |key: &str| date.get(key).and_then(Value::as_u64).filter(|n| *n > 0);
        if let (Some(month), Some(day)) = (number("month"), number("day")) {
            let birthday = match number("year") {
                Some(year) => format!("{year:04}-{month:02}-{day:02}"),
                None => format!("--{month:02}{day:02}"),
            };
            card.text("BDAY", &birthday);
        }
    }
    if let Some(organization) = items(person, "organizations").next() {
        card.text("ORG", text(organization, "name").unwrap_or_default());
        card.text("TITLE", text(organization, "title").unwrap_or_default());
    }
    if let Some(biography) = items(person, "biographies").next() {
        card.text("NOTE", text(biography, "value").unwrap_or_default());
    }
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
