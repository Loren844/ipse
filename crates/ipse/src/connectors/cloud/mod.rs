//! The Google and Microsoft connectors (`docs/connectors/google.md`,
//! `docs/connectors/microsoft.md`): keep the agenda and the contacts of an account in
//! sync, read only, signed in with the provider's own page (OAuth, PKCE).
//!
//! Decision 0008, rung 1: the Calendar, People and Graph APIs are the providers'
//! official way to let other apps read them. Events and contacts are written as
//! iCalendar and vCard and read by the same code as a file or a CalDAV server
//! ([`compose`]), so that they give the same records; the sessions follow the CalDAV
//! connector's: the person chooses what to follow among what was found, only what
//! changed is read, and the first session of each day reads everything.

pub(crate) mod compose;
mod google;
pub(crate) mod http;
mod microsoft;
pub(crate) mod oauth;

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use ipse_protocol::connector::{Session, SessionResult};
use ipse_protocol::{
    Access, DoneSummary, ErrorCode, FileAccess, Localized, Manifest, Mode, PROTOCOL_VERSION,
    Record, Secret, SyncSettings,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::contacts::Country;
use super::dav::{Found, Read};
use http::{Api, Client, Failure};
use oauth::{Https, Provider, Tokens};

pub(crate) use oauth::{GOOGLE, MICROSOFT, provider};

/// The Google connector's identifier.
pub(crate) const GOOGLE_ID: &str = GOOGLE.id;
/// The Microsoft connector's identifier.
pub(crate) const MICROSOFT_ID: &str = MICROSOFT.id;

/// The secret holding the account's [`Tokens`].
pub(crate) const TOKENS_SECRET: &str = "oauth";

/// Pages read at most from one list, so that a server that never ends its pages
/// cannot hold a session for ever.
const MAX_PAGES: usize = 1000;

/// The built-in manifest of `provider` (`docs/spec/connectors.md`, section 2).
pub(crate) fn manifest(provider: Provider) -> Manifest {
    let localized = |pairs: [(&str, String); 2]| {
        Localized::ByLanguage(pairs.into_iter().map(|(l, t)| (l.to_owned(), t)).collect())
    };
    let name = provider.name;
    Manifest {
        protocol: PROTOCOL_VERSION,
        id: provider.id.to_owned(),
        name: localized([
            ("en", format!("{name} account")),
            ("fr", format!("Compte {name}")),
        ]),
        summary: localized([
            (
                "en",
                format!("Your agenda and your contacts at {name}, kept in sync, read only."),
            ),
            (
                "fr",
                format!(
                    "Votre agenda et vos contacts chez {name}, synchronisés, en lecture seule."
                ),
            ),
        ]),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        command: vec!["ipse".into(), "connector".into(), provider.id.into()],
        modes: vec![Mode::Sync],
        rung: 1,
        kinds: vec![
            super::calendar::KIND.to_owned(),
            super::contacts::KIND.to_owned(),
        ],
        category: "agenda".to_owned(),
        access: Access {
            network: provider
                .api
                .iter()
                .chain(&[provider_login(provider)])
                .filter_map(|url| url.strip_prefix("https://"))
                .filter_map(|rest| rest.split('/').next())
                .map(str::to_owned)
                .collect(),
            files: FileAccess::None,
            secrets: vec![TOKENS_SECRET.to_owned()],
        },
        sync: Some(SyncSettings {
            default_every: "15m".to_owned(),
        }),
    }
}

fn provider_login(provider: Provider) -> &'static str {
    if provider.id == GOOGLE.id {
        "https://oauth2.googleapis.com/"
    } else {
        "https://login.microsoftonline.com/"
    }
}

/// What a read of a collection gave.
#[derive(Debug, Default)]
pub(crate) struct Delta {
    /// Events as iCalendar objects, or vCards.
    items: Vec<String>,
    /// Where the next session resumes.
    token: Option<String>,
    /// Something was removed, or the token refused: everything is read again.
    whole: bool,
}

impl Delta {
    fn whole() -> Self {
        Self {
            whole: true,
            ..Self::default()
        }
    }
}

/// What the connector remembers between sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Cursor {
    /// The day, in the vault's time zone, of the last whole read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    day: Option<String>,
    /// Every calendar and address book found, to choose from.
    #[serde(default)]
    pub(crate) found: Vec<Found>,
    /// The token of each chosen collection, by its id.
    #[serde(default)]
    collections: BTreeMap<String, String>,
}

/// Runs one session of `provider`.
pub(crate) fn run(
    provider: Provider,
    input: impl BufRead,
    output: impl Write,
) -> SessionResult<()> {
    let (mut session, hello) =
        Session::open(input, output, provider.id, env!("CARGO_PKG_VERSION"))?;
    let french = hello.language == "fr";
    if hello.mode != Mode::Sync {
        session.error(
            ErrorCode::Unsupported,
            say(
                french,
                "This connector keeps an account in sync; it imports no file.",
                "Ce connecteur synchronise un compte ; il n'importe aucun fichier.",
            ),
        )?;
        return session.finish();
    }
    let full = session.wait_start()?;
    let Some(tokens) = hello
        .secrets
        .get(TOKENS_SECRET)
        .and_then(|s| serde_json::from_str::<Tokens>(s.expose()).ok())
    else {
        session.error(
            ErrorCode::Auth,
            say(
                french,
                "This account's sign-in is missing from the keychain. Connect the account again.",
                "La connexion à ce compte manque dans le trousseau. Connectez à nouveau le compte.",
            ),
        )?;
        return session.finish();
    };
    let now = Timestamp::now();
    let access = match provider.access(&Https(provider.name), &tokens, now.as_second()) {
        Ok((access, renewed)) => {
            if let Some(renewed) = renewed
                && let Ok(json) = serde_json::to_string(&renewed)
            {
                session.renew_secret(TOKENS_SECRET, Secret::new(json))?;
            }
            access
        }
        Err(failure) => return fail(session, &failure, french),
    };
    let client = Client::new(provider.name, provider.api, &access);
    let cursor = hello
        .cursor
        .clone()
        .filter(|_| !full)
        .and_then(|c| serde_json::from_value::<Cursor>(c).ok())
        .unwrap_or_default();
    let asked = Asked {
        language: &hello.language,
        time_zone: &hello.time_zone,
        config: &hello.config,
    };
    match sync(provider, &client, &asked, cursor, full, now) {
        Ok(Synced {
            records,
            cursor,
            complete,
            upserts,
            report,
        }) => {
            session.push(records, serde_json::to_value(&cursor).ok())?;
            let sent = session.flush()?.accepted;
            if let Some(message) = report {
                session.progress(sent, Some(sent), Some(message))?;
            }
            session.done(DoneSummary {
                upserts,
                complete,
                ..DoneSummary::default()
            })?;
            session.finish()
        }
        Err(failure) => fail(session, &failure, french),
    }
}

/// What a session found.
#[derive(Debug)]
struct Synced {
    records: Vec<Record>,
    cursor: Cursor,
    complete: bool,
    upserts: u64,
    report: Option<String>,
}

fn list(provider: Provider, api: &dyn Api) -> Result<Vec<Found>, Failure> {
    if provider.id == GOOGLE.id {
        google::list(api)
    } else {
        microsoft::list(api)
    }
}

fn read(
    provider: Provider,
    api: &dyn Api,
    found: &Found,
    token: Option<&str>,
    now: Timestamp,
) -> Result<Delta, Failure> {
    if provider.id == GOOGLE.id {
        google::read(api, found, token)
    } else {
        microsoft::read(api, found, token, now)
    }
}

/// The collections chosen in the instance's config; `None` until the person chose.
fn chosen(config: &serde_json::Map<String, Value>) -> Option<Vec<String>> {
    config
        .get("collections")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
}

/// What the session was asked, from `hello`.
#[derive(Debug, Clone, Copy)]
struct Asked<'a> {
    language: &'a str,
    time_zone: &'a str,
    config: &'a serde_json::Map<String, Value>,
}

/// Lists the collections, then reads what changed in the chosen ones, or all of them.
fn sync(
    provider: Provider,
    api: &dyn Api,
    hello: &Asked<'_>,
    mut cursor: Cursor,
    full: bool,
    now: Timestamp,
) -> Result<Synced, Failure> {
    let french = hello.language == "fr";
    let time_zone = TimeZone::get(hello.time_zone).unwrap_or(TimeZone::UTC);
    let today = now.to_zoned_datetime(time_zone.clone()).date().to_string();
    cursor.found = list(provider, api)?;
    let Some(chosen) = chosen(hello.config) else {
        return Ok(Synced {
            records: Vec::new(),
            cursor,
            complete: false,
            upserts: 0,
            report: None,
        });
    };
    let chosen: Vec<&Found> = cursor
        .found
        .iter()
        .filter(|f| chosen.contains(&f.url))
        .collect();
    let country = Country::of_time_zone(hello.time_zone);
    let mut whole = full
        || cursor.day.as_deref() != Some(today.as_str())
        || chosen
            .iter()
            .any(|f| !cursor.collections.contains_key(&f.url));
    let mut tokens = BTreeMap::new();
    let mut reader = Read::new(time_zone.clone(), now, country);
    if !whole {
        for found in &chosen {
            let token = cursor.collections.get(&found.url).map(String::as_str);
            let delta = read(provider, api, found, token, now)?;
            if delta.whole {
                whole = true;
                break;
            }
            for item in &delta.items {
                reader.add(found.kind, item);
            }
            if let Some(token) = delta.token.or_else(|| token.map(str::to_owned)) {
                tokens.insert(found.url.clone(), token);
            }
        }
    }
    if whole {
        reader = Read::new(time_zone, now, country);
        tokens.clear();
        for found in &chosen {
            let delta = read(provider, api, found, None, now)?;
            for item in &delta.items {
                reader.add(found.kind, item);
            }
            if let Some(token) = delta.token {
                tokens.insert(found.url.clone(), token);
            }
        }
        cursor.day = Some(today);
    }
    cursor.collections = tokens;
    let (records, upserts, report) = reader.finish(french);
    Ok(Synced {
        records,
        cursor,
        complete: whole,
        upserts,
        report,
    })
}

fn fail<R: BufRead, W: Write>(
    mut session: Session<R, W>,
    failure: &Failure,
    french: bool,
) -> SessionResult<()> {
    session.error_retry(
        failure.code,
        failure.retry_after.clone(),
        failure.message(french),
    )?;
    session.finish()
}

fn say(french: bool, en: &str, fr: &str) -> String {
    if french { fr } else { en }.to_owned()
}

#[cfg(test)]
mod tests;
