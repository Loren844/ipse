//! Syncing the sources the person subscribed to (`docs/spec/connectors.md`, section 7):
//! runs an instance's connector in mode `sync`, turns what it sent into vault files,
//! records the change in the history and remembers when it ran.

use std::collections::BTreeMap;

use jiff::Timestamp;

use crate::Result;
use crate::connector::{
    Community, Instance, Launch, Outcome, RunRecord, SecretStore, SyncState, record_run,
    run_session, secret_key,
};
use crate::journal::Journal;
use crate::materialize::{
    EventsSummary, HomeSummary, LocationSummary, PHOTOS, PRESENCE, PeopleSummary, PhotosSummary,
    VISIT, WATCHED, WatchingSummary, calendar_to_events, contacts_to_people, home_to_vault,
    location_to_vault, photos_to_vault, watching_to_vault,
};
use crate::tasks::Tasks;
use crate::vault::{DateTime, Source, Vault};

/// What the core needs to know about a built-in connector that syncs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Syncable {
    /// The connector: `calendar`.
    pub connector: &'static str,
    /// The record kinds it sends.
    pub kinds: &'static [&'static str],
    /// The secrets it reads from the keychain.
    pub secrets: &'static [&'static str],
}

/// The connectors that sync, built into Ipse.
pub const SYNCABLE: [Syncable; 7] = [
    Syncable {
        connector: "calendar",
        kinds: &["calendar.event"],
        secrets: &["url"],
    },
    // An account on a CalDAV and CardDAV server: its agenda and its contacts
    // (`docs/connectors/dav.md`).
    Syncable {
        connector: "dav",
        kinds: &["calendar.event", "contact.card"],
        secrets: &["password"],
    },
    // A Google account, signed in with Google's page: its agenda and its contacts
    // (`docs/connectors/google.md`). The secret holds its OAuth tokens.
    Syncable {
        connector: "google",
        kinds: &["calendar.event", "contact.card"],
        secrets: &["oauth"],
    },
    // A Microsoft 365 or Outlook.com account: its agenda and its contacts
    // (`docs/connectors/microsoft.md`).
    Syncable {
        connector: "microsoft",
        kinds: &["calendar.event", "contact.card"],
        secrets: &["oauth"],
    },
    // The person's own Home Assistant: when they are at home, and in which zones, and,
    // when they ask, the stays of their phone's positions
    // (`docs/connectors/homeassistant.md`).
    Syncable {
        connector: "homeassistant",
        kinds: &[PRESENCE, VISIT],
        secrets: &["token"],
    },
    // The person's own Jellyfin: the films and series they watch
    // (`docs/connectors/jellyfin.md`).
    Syncable {
        connector: "jellyfin",
        kinds: &[WATCHED],
        secrets: &["key"],
    },
    // The person's own Immich: who is on their photos (`docs/connectors/immich.md`).
    Syncable {
        connector: "immich",
        kinds: &[PHOTOS],
        secrets: &["key"],
    },
];

/// The built-in connector `connector`, if it syncs.
#[must_use]
pub fn syncable(connector: &str) -> Option<Syncable> {
    SYNCABLE.into_iter().find(|s| s.connector == connector)
}

/// How to start `instance`'s connector for a sync, with its secrets from the keychain.
fn launch(
    vault: &Vault,
    instance: &Instance,
    secrets: &dyn SecretStore,
    options: &SyncOptions,
    syncable: &Syncable,
) -> Result<Launch> {
    let mut found = BTreeMap::new();
    for name in syncable.secrets {
        if let Some(secret) = secrets.get(&secret_key(vault.root(), &instance.id, name))? {
            found.insert((*name).to_owned(), secret);
        }
    }
    let mut command = options.command.clone();
    command.push(instance.connector.clone());
    let mut launch = Launch::new(
        command,
        &instance.id,
        &options.language,
        vault.settings().time_zone_name(),
    );
    launch.mode = ipse_protocol::Mode::Sync;
    launch.secrets = found;
    launch.kinds = Some(syncable.kinds.iter().map(|&k| k.to_owned()).collect());
    launch.config.clone_from(&instance.config);
    launch.full = options.full;
    Ok(launch)
}

/// How to start the community connector behind `instance` (issue #331), as the person
/// approved it, with the record kinds it declared and its version.
fn community_launch(
    vault: &Vault,
    instance: &Instance,
    secrets: &dyn SecretStore,
    options: &SyncOptions,
) -> Result<(Launch, Vec<String>, Option<String>)> {
    let community = Community::load(vault.root())?;
    let installed = community.get(&instance.connector).ok_or_else(|| {
        crate::Error::Refused(format!(
            "Ipse cannot sync {} sources: no such connector is installed.",
            instance.connector
        ))
    })?;
    let mut launch = installed.launch(
        ipse_protocol::Mode::Sync,
        &instance.id,
        &options.language,
        vault.settings().time_zone_name(),
    )?;
    // Only the secrets the person saw in the manifest they approved.
    for name in &installed.manifest.access.secrets {
        if let Some(secret) = secrets.get(&secret_key(vault.root(), &instance.id, name))? {
            launch.secrets.insert(name.clone(), secret);
        }
    }
    launch.config.clone_from(&instance.config);
    launch.full = options.full;
    Ok((
        launch,
        installed.manifest.kinds.clone(),
        Some(installed.manifest.version.clone()),
    ))
}

/// What one sync did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Synced {
    /// How the connector's session ended.
    pub outcome: Outcome,
    /// Items the source no longer holds, recorded as removed.
    pub removed: u64,
    /// The connector's progress messages.
    pub progress: Vec<String>,
    /// What changed in the events, for a calendar.
    pub events: Option<EventsSummary>,
    /// What changed in the people, for contacts.
    pub people: Option<PeopleSummary>,
    /// The stays at home and in zones, for Home Assistant.
    pub home: Option<HomeSummary>,
    /// The films and episodes watched, for Jellyfin.
    pub watching: Option<WatchingSummary>,
    /// The people of the photos, for Immich.
    pub photos: Option<PhotosSummary>,
    /// The places and visits of the phone's positions, for Home Assistant.
    pub location: Option<LocationSummary>,
    /// Tasks made for the person's AI from what the sync brought.
    pub tasks: usize,
    /// Possible duplicates proposed to the person after the sync.
    pub duplicates: usize,
}

impl Synced {
    /// True when the connector sent everything it had to.
    #[must_use]
    pub fn succeeded(&self) -> bool {
        matches!(self.outcome, Outcome::Done(_))
    }
}

/// How to sync.
#[derive(Debug, Clone)]
pub struct SyncOptions {
    /// How to start a built-in connector, without its name: `["ipse", "connector"]`.
    pub command: Vec<String>,
    /// The language of the connector's messages: `en` for the command line.
    pub language: String,
    /// Fetch everything, ignoring what the connector remembers.
    pub full: bool,
    /// The time of the sync.
    pub now: Timestamp,
}

/// What the records of the servers followed for one of their people became: the
/// `home`, `watching` and `photos` state logs.
type StateLogs = (
    Option<HomeSummary>,
    Option<WatchingSummary>,
    Option<PhotosSummary>,
);

/// Turns the records of `kinds` that make state logs into them.
fn to_state_logs(
    vault: &Vault,
    journal: &Journal,
    instance: &str,
    kinds: &[&str],
    change: &mut crate::vault::Change<'_>,
) -> Result<StateLogs> {
    let home = if kinds.contains(&PRESENCE) {
        Some(home_to_vault(vault, journal, instance, change)?)
    } else {
        None
    };
    let watching = if kinds.contains(&WATCHED) {
        Some(watching_to_vault(vault, journal, instance, change)?)
    } else {
        None
    };
    let photos = if kinds.contains(&PHOTOS) {
        Some(photos_to_vault(vault, journal, instance, change)?)
    } else {
        None
    };
    Ok((home, watching, photos))
}

/// Syncs `instance` of the vault: runs its connector, writes what it sent to the
/// journal, then to the vault, and records the run in `.ipse/sync.toml` and in the log
/// of runs ([`record_run`]).
///
/// What the connector sent is written to the vault even when the session failed
/// midway: it is valid, and removals only come from a session that sent everything.
///
/// # Errors
///
/// [`Error::Refused`](crate::Error::Refused) for a connector that does not sync;
/// keychain errors from `secrets`; [`Error::Io`](crate::Error::Io) when the connector
/// cannot start or the journal, the vault or its history cannot be written. A failure
/// of the source itself (unreachable, link reset…) is in [`Synced::outcome`].
pub fn sync_instance(
    vault: &Vault,
    instance: &Instance,
    secrets: &dyn SecretStore,
    options: &SyncOptions,
) -> Result<Synced> {
    let root = vault.root();
    let (launch, kinds, community) = match syncable(&instance.connector) {
        Some(syncable) => (
            launch(vault, instance, secrets, options, &syncable)?,
            syncable.kinds.iter().map(|&k| k.to_owned()).collect(),
            None,
        ),
        None => community_launch(vault, instance, secrets, options)?,
    };

    let mut journal = Journal::new(root);
    let report = run_session(&mut journal, &launch)?;
    // A token the service renewed replaces the old one, even when the session failed
    // after: the old one may no longer work.
    report
        .renewed
        .iter()
        .try_for_each(|(name, value)| secrets.set(&secret_key(root, &instance.id, name), value))?;

    let message = match &community {
        Some(version) => format!(
            "Sync {} (community connector {} {version})",
            instance.id, instance.connector
        ),
        None => format!("Sync {}", instance.id),
    };
    let synced = into_vault(
        vault,
        &journal,
        report,
        (&instance.id, "sync"),
        &kinds,
        &message,
        options.now,
    )?;
    SyncState::load(root)?.record(&instance.id, options.now, synced.succeeded())?;
    Ok(synced)
}

/// Imports `file` with the community connector `connector` the person installed (issue
/// #331), as the person approved it: its records go to the journal under the
/// connector's id, then to the vault, and the run is recorded in the log of runs.
///
/// # Errors
///
/// [`Error::Refused`](crate::Error::Refused) when no such connector is installed, its
/// manifest changed since it was, or it reads no file; [`Error::Io`](crate::Error::Io)
/// when the connector cannot start or the journal, the vault or its history cannot be
/// written. A failure of the connector itself is in [`Synced::outcome`].
pub fn import_with(
    vault: &Vault,
    connector: &str,
    file: &std::path::Path,
    language: &str,
    now: Timestamp,
) -> Result<Synced> {
    let community = Community::load(vault.root())?;
    let installed = community.get(connector).ok_or_else(|| {
        crate::Error::Refused(format!(
            "No connector {connector} is installed: `ipse connector list` shows those that are."
        ))
    })?;
    if installed.manifest.access.files != ipse_protocol::FileAccess::Picked {
        return Err(crate::Error::Refused(format!(
            "The connector {connector} reads no file: it was not given access to any."
        )));
    }
    let mut launch = installed.launch(
        ipse_protocol::Mode::Import,
        connector,
        language,
        vault.settings().time_zone_name(),
    )?;
    launch.files = vec![file.to_owned()];
    let mut journal = Journal::new(vault.root());
    let report = run_session(&mut journal, &launch)?;
    let message = format!(
        "Import {connector} (community connector {} {})",
        installed.manifest.name.get("en"),
        installed.manifest.version
    );
    into_vault(
        vault,
        &journal,
        report,
        (connector, "import"),
        &installed.manifest.kinds,
        &message,
        now,
    )
}

/// Turns what the session of `source` (its journal source, and `import` or `sync`)
/// wrote into files of the kinds Ipse knows among `kinds`, commits them with `message`,
/// finds the tasks and duplicates they bring, and records the run.
fn into_vault(
    vault: &Vault,
    journal: &Journal,
    report: crate::connector::Report,
    (source, mode): (&str, &str),
    kinds: &[String],
    message: &str,
    now: Timestamp,
) -> Result<Synced> {
    let root = vault.root();
    let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
    let kinds = kinds.as_slice();
    // The person's own edits are recorded first, so that the sync never hides them.
    let history = vault.history()?;
    let mut change = history.change(Source::Connector(source.to_owned()))?;
    let events = if kinds.contains(&"calendar.event") {
        Some(calendar_to_events(
            vault,
            journal,
            source,
            &mut change,
            now,
        )?)
    } else {
        None
    };
    let people = if kinds.contains(&"contact.card") {
        Some(contacts_to_people(vault, journal, source, &mut change)?)
    } else {
        None
    };
    let (home, watching, photos) = to_state_logs(vault, journal, source, kinds, &mut change)?;
    let location = if kinds.contains(&VISIT) {
        Some(location_to_vault(vault, journal, source, &mut change)?)
    } else {
        None
    };
    let touched = change.paths();
    change.commit(message)?;
    let tasks = Tasks::new(vault).extract_from(&touched)?;

    let mut run = RunRecord::new(
        DateTime::at(now, vault.settings().time_zone()).to_string(),
        source,
        mode,
        &report,
        journal.recovered(),
    );
    if let Some(events) = &events {
        run.events(events);
    }
    if let Some(people) = &people {
        run.people(people);
    }
    run.tasks = tasks as u64;
    record_run(root, &run)?;

    let duplicates = crate::duplicates::propose(vault)?;
    Ok(Synced {
        duplicates,
        outcome: report.outcome,
        removed: report.removed,
        progress: report.progress,
        events,
        people,
        home,
        watching,
        photos,
        location,
        tasks,
    })
}
