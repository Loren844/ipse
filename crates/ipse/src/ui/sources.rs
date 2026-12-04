//! The Sources screen's API (issue #152): what feeds the memory, adding to it and
//! following it, as `ipse import`, `ipse calendar` and `ipse sync` do.
//!
//! A calendar's secret link, or an account's app password (issue #154), arrives in a
//! request body and goes straight to the system keychain: it is never written to a
//! file, a log or an answer.

use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use ipse_core::connector::{Community, Instances, SyncState, runs};
use ipse_core::rights::Gateway;
use ipse_core::sync::{SyncOptions, sync_instance};
use ipse_core::time::Timestamp;
use ipse_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::State;
use super::history::{RunView, run_view};
use crate::cmd::calendar::{DEFAULT_EVERY, NotFollowed, follow, unfollow};
use crate::cmd::cloud::{self as cloud_account, NotSignedIn, SIGN_IN_WAIT};
use crate::cmd::connector;
use crate::cmd::dav::{self as account, NotConnected};
use crate::cmd::server::{self, NotConnected as ServerNotConnected};
use crate::cmd::sync::connector_command;
use crate::connectors::cloud;
use crate::connectors::dav::Kind;
use crate::keychain::secrets;

/// Runs read to list the sources and their last import.
const RUNS: usize = 2000;

/// Files the screen imports, by their extension.
pub(crate) const IMPORTABLE: [&str; 6] = ["vcf", "vcard", "ics", "ical", "ifb", "json"];

/// One source of the memory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct SourceView {
    /// The source's name in the journal: `contacts`, `calendar-2`, `google-timeline`…
    instance: String,
    /// The connector behind it: `contacts`, `calendar`, `google-timeline`…
    connector: String,
    /// The name the person gave a followed source.
    name: Option<String>,
    /// Whether Ipse follows it (syncs it on its own), rather than importing files.
    followed: bool,
    /// How often a followed source syncs, in minutes.
    every_minutes: Option<u32>,
    /// Failures in a row of a followed source.
    failures: u32,
    /// Its last import or sync.
    last: Option<RunView>,
    /// How many imports and syncs it had.
    runs: u32,
    /// For a calendars and contacts account: what was found on it, and what is followed.
    account: Option<AccountView>,
    /// For a server followed for one of its people (Home Assistant, Jellyfin): whom
    /// it has, and whom Ipse follows.
    server: Option<ServerView>,
    /// Brought by a community connector the person installed (issue #331).
    community: bool,
}

/// A community connector: installed, or found in a folder before it is (issue #331).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct CommunityView {
    /// Its id: also its journal source when it imports.
    id: String,
    /// Its name and summary, in the interface's language when it has them.
    name: String,
    summary: String,
    version: String,
    /// Decision 0008: 1 official API, 2 device, 3 relay, 4 file export.
    rung: u8,
    /// `import`, `sync`, `watch`.
    modes: Vec<String>,
    /// Hosts it may contact; `*` for the address the person gives it.
    network: Vec<String>,
    /// Whether it reads the files the person gives it.
    files: bool,
    /// The secrets the keychain keeps for it.
    secrets: Vec<String>,
    /// The record kinds it brings, and their category.
    kinds: Vec<String>,
    category: String,
    /// Its folder on this computer.
    folder: String,
    /// For an installed one: why it does not run now, `changed` (its manifest changed
    /// since it was installed) or `missing` (its folder is gone).
    problem: Option<String>,
}

/// What `POST /api/sources/community/inspect` answers: the connector found in a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct CommunityOffer {
    /// `found`, `problems` (its manifest must be fixed), `no_connector` or `not_here`
    /// (installing is done on the computer that runs `ipse serve`).
    outcome: String,
    connector: Option<CommunityView>,
    /// What is wrong in its manifest, in English for its author.
    problems: Vec<String>,
    /// What to send back to install it: the manifest as it was shown.
    fingerprint: Option<String>,
}

/// The people of a server followed for one of them (issues #225, #227).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct ServerView {
    /// Whom Ipse follows, like `person.ines`; `None` until the person chose.
    chosen: Option<String>,
    choices: Vec<ChoiceView>,
    /// Its address is `http://`, on the home network: the token goes unencrypted there.
    plain: bool,
    /// For Home Assistant: whether it also reads the phone's positions (issue #208).
    positions: Option<bool>,
}

/// Someone of a server: a person of Home Assistant, a user of Jellyfin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct ChoiceView {
    /// What the screen sends back to follow them.
    id: String,
    /// Their name on the server.
    name: String,
}

/// The calendars and address books of an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct AccountView {
    /// Whether the person chose what to follow; until then nothing is.
    chosen: bool,
    collections: Vec<CollectionView>,
}

/// One calendar or address book of an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct CollectionView {
    /// Its address on the server: what the screen sends back to follow it.
    url: String,
    /// `calendar` or `contacts`.
    kind: String,
    /// Its name on the server.
    name: String,
    followed: bool,
}

/// What `GET /api/sources` answers, and every change of the screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct SourcesView {
    /// Followed sources first, then the others, the most recent first.
    sources: Vec<SourceView>,
    /// The providers this copy of Ipse signs in to (`google`, `microsoft`): those whose
    /// app it was built with.
    sign_in: Vec<String>,
    /// The community connectors installed, in the order they were.
    community: Vec<CommunityView>,
}

/// What a change of the screen did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct SourcesChange {
    /// `imported`, `followed` (and synced), `kept` (followed, the calendar could not be
    /// reached: Ipse tries again), `connected` (an account, its collections to choose),
    /// `synced`, `unfollowed`; or why not: `not_supported` (a file Ipse cannot import),
    /// `bad_file`, `bad_link`, `bad_address`, `already`, `failed`, `not_connected`,
    /// `keychain`.
    outcome: String,
    /// For `already`: the name the calendar or the account is followed under; for
    /// `unfollowed`, the name it had. For `failed` and `not_connected`: the connector's
    /// error code, as in the runs.
    detail: Option<String>,
    /// The source the change was about, as it now is.
    source: Option<String>,
    /// Every source, after the change.
    sources: SourcesView,
}

/// `POST /api/sources/follow`.
#[derive(Debug, Deserialize)]
struct FollowBody {
    link: String,
    name: Option<String>,
}

/// `POST /api/sources/connect`.
#[derive(Debug, Deserialize)]
struct ConnectBody {
    url: String,
    user: String,
    password: String,
    name: Option<String>,
}

/// `POST /api/sources/connect-server`.
#[derive(Debug, Deserialize)]
struct ConnectServerBody {
    /// `homeassistant` or `jellyfin`.
    connector: String,
    url: String,
    token: String,
    name: Option<String>,
}

/// `POST /api/sources/choose-one`.
#[derive(Debug, Deserialize)]
struct ChooseOneBody {
    instance: String,
    choice: String,
}

/// `POST /api/sources/positions`.
#[derive(Debug, Deserialize)]
struct PositionsBody {
    instance: String,
    on: bool,
}

/// `POST /api/sources/choose`.
#[derive(Debug, Deserialize)]
struct ChooseBody {
    instance: String,
    collections: Vec<String>,
}

/// `POST /api/sources/community/inspect`.
#[derive(Debug, Deserialize)]
struct FolderBody {
    folder: String,
}

/// `POST /api/sources/community/install`.
#[derive(Debug, Deserialize)]
struct InstallBody {
    folder: String,
    fingerprint: String,
    #[serde(default)]
    secrets: std::collections::BTreeMap<String, String>,
}

/// `POST /api/sources/community/remove`.
#[derive(Debug, Deserialize)]
struct RemoveBody {
    id: String,
}

/// `POST /api/sources/sync` and `/api/sources/unfollow`.
#[derive(Debug, Deserialize)]
struct InstanceBody {
    instance: String,
}

/// The sources of the memory.
///
/// # Errors
///
/// Errors reading the subscriptions, their state or the log of runs.
pub(crate) fn view(gateway: &Gateway) -> Result<SourcesView> {
    let root = gateway.vault().root();
    let installed = Community::load(root)?;
    let is_community = |connector: &str| installed.get(connector).is_some();
    let instances = Instances::load(root)?;
    let state = SyncState::load(root)?;
    let runs = runs(root, RUNS)?;
    let mut sources: Vec<SourceView> = instances
        .list()
        .iter()
        .map(|instance| {
            Ok(SourceView {
                instance: instance.id.clone(),
                connector: instance.connector.clone(),
                name: Some(instance.name.clone()),
                followed: true,
                every_minutes: u32::try_from(instance.every.as_secs() / 60).ok(),
                failures: state.last(&instance.id).map_or(0, |run| run.failures),
                last: None,
                runs: 0,
                account: account::is_account(&instance.connector)
                    .then(|| account_view(gateway, instance))
                    .transpose()?,
                server: server::kind_of(&instance.connector)
                    .map(|kind| server_view(gateway, kind, instance))
                    .transpose()?,
                community: is_community(&instance.connector),
            })
        })
        .collect::<Result<_>>()?;
    // The log is newest first: the first run of an instance is its last. A source
    // that synced and is no longer followed is gone: its runs stay in the history.
    for run in runs {
        let at = sources.iter().position(|s| s.instance == run.instance);
        let source = if let Some(at) = at {
            &mut sources[at]
        } else {
            if run.mode != "import" {
                continue;
            }
            sources.push(SourceView {
                connector: connector_of(&run.instance).to_owned(),
                instance: run.instance.clone(),
                name: None,
                followed: false,
                every_minutes: None,
                failures: 0,
                last: None,
                runs: 0,
                account: None,
                server: None,
                community: is_community(connector_of(&run.instance)),
            });
            let last = sources.len() - 1;
            &mut sources[last]
        };
        source.runs = source.runs.saturating_add(1);
        if source.last.is_none() {
            source.last = Some(run_view(run));
        }
    }
    let sign_in = cloud::oauth::PROVIDERS
        .iter()
        .filter(|p| p.client().is_some())
        .map(|p| p.id.to_owned())
        .collect();
    let language = gateway.vault().settings().language().code();
    let community = installed
        .list()
        .iter()
        .map(|c| {
            let mut view = community_view(&c.manifest, &c.folder, language);
            view.problem = c.problem().map(str::to_owned);
            view
        })
        .collect();
    Ok(SourcesView {
        sources,
        sign_in,
        community,
    })
}

/// A community connector as the screen shows it.
fn community_view(
    manifest: &ipse_protocol::Manifest,
    folder: &Path,
    language: &str,
) -> CommunityView {
    CommunityView {
        id: manifest.id.clone(),
        name: manifest.name.get(language).to_owned(),
        summary: manifest.summary.get(language).to_owned(),
        version: manifest.version.clone(),
        rung: manifest.rung,
        modes: manifest
            .modes
            .iter()
            .map(|m| {
                match m {
                    ipse_protocol::Mode::Import => "import",
                    ipse_protocol::Mode::Sync => "sync",
                    ipse_protocol::Mode::Watch => "watch",
                }
                .to_owned()
            })
            .collect(),
        network: manifest.access.network.clone(),
        files: manifest.access.files == ipse_protocol::FileAccess::Picked,
        secrets: manifest.access.secrets.clone(),
        kinds: manifest.kinds.clone(),
        category: manifest.category.clone(),
        folder: folder.to_string_lossy().into_owned(),
        problem: None,
    }
}

/// A change about community connectors (issue #331): `inspect` a folder, `install` the
/// connector the person saw, `remove` one. `served`: by `ipse serve`, where a folder
/// is one of the server's, not the person's: installing is done there with
/// `ipse connector add`.
///
/// # Errors
///
/// [`Error::Refused`] for a body that cannot be read; errors of the memory, its lists
/// or the keychain.
pub(crate) fn community(
    gateway: &mut Gateway,
    action: &str,
    body: &[u8],
    served: bool,
) -> Result<Option<Vec<u8>>> {
    match action {
        "inspect" => {
            let body: FolderBody = read(body)?;
            let language = gateway.vault().settings().language().code().to_owned();
            let offer = if served {
                CommunityOffer {
                    outcome: "not_here".to_owned(),
                    connector: None,
                    problems: Vec::new(),
                    fingerprint: None,
                }
            } else {
                match connector::inspect(Path::new(body.folder.trim())) {
                    Ok(offer) => CommunityOffer {
                        outcome: if offer.problems.is_empty() {
                            "found"
                        } else {
                            "problems"
                        }
                        .to_owned(),
                        connector: Some(community_view(&offer.manifest, &offer.folder, &language)),
                        fingerprint: Some(offer.fingerprint()),
                        problems: offer.problems,
                    },
                    Err(Error::Refused(_)) => CommunityOffer {
                        outcome: "no_connector".to_owned(),
                        connector: None,
                        problems: Vec::new(),
                        fingerprint: None,
                    },
                    Err(error) => return Err(error),
                }
            };
            Ok(Some(to_json(&offer)))
        }
        "install" => {
            let body: InstallBody = read(body)?;
            if served {
                return answer(gateway, "not_here", None, None).map(|v| Some(to_json(&v)));
            }
            let offer = match connector::inspect(Path::new(body.folder.trim())) {
                Ok(offer) => offer,
                Err(Error::Refused(_)) => {
                    return answer(gateway, "no_connector", None, None).map(|v| Some(to_json(&v)));
                }
                Err(error) => return Err(error),
            };
            // What is installed is exactly what the person saw: a manifest changed in
            // between is shown again.
            if offer.fingerprint() != body.fingerprint || !offer.problems.is_empty() {
                return answer(gateway, "changed", None, None).map(|v| Some(to_json(&v)));
            }
            let id = offer.manifest.id.clone();
            let installed = connector::install(
                gateway.vault(),
                &offer,
                serde_json::Map::new(),
                &body.secrets,
                &*secrets(),
            );
            let change = match installed {
                Ok(_) => answer(gateway, "installed", Some(id.clone()), Some(id))?,
                Err(Error::Refused(message)) => {
                    answer(gateway, "missing_secret", Some(message), None)?
                }
                Err(error) => return Err(error),
            };
            Ok(Some(to_json(&change)))
        }
        "remove" => {
            let body: RemoveBody = read(body)?;
            let removed = connector::uninstall(gateway.vault(), &body.id, &*secrets())?;
            let outcome = if removed { "removed" } else { "not_installed" };
            answer(gateway, outcome, Some(body.id), None).map(|v| Some(to_json(&v)))
        }
        _ => Ok(None),
    }
}

/// An answer of the screen, as JSON.
fn to_json(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_default()
}

/// What was found on the account `instance`, and what is followed.
fn account_view(
    gateway: &Gateway,
    instance: &ipse_core::connector::Instance,
) -> Result<AccountView> {
    let chosen = account::chosen(instance);
    let collections = account::found(gateway.vault(), &instance.id)?
        .into_iter()
        .map(|found| CollectionView {
            followed: chosen.as_ref().is_some_and(|c| c.contains(&found.url)),
            kind: match found.kind {
                Kind::Calendar => "calendar",
                Kind::Contacts => "contacts",
            }
            .to_owned(),
            url: found.url,
            name: found.name,
        })
        .collect();
    Ok(AccountView {
        chosen: chosen.is_some(),
        collections,
    })
}

/// The people of the server `instance`, and whom Ipse follows.
fn server_view(
    gateway: &Gateway,
    kind: &server::Kind,
    instance: &ipse_core::connector::Instance,
) -> Result<ServerView> {
    let choices = server::found(gateway.vault(), &instance.id)?
        .into_iter()
        .map(|found| ChoiceView {
            id: found.id,
            name: found.name,
        })
        .collect();
    let plain = instance
        .config
        .get("url")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|url| url.starts_with("http://"));
    Ok(ServerView {
        chosen: server::chosen(kind, instance),
        choices,
        plain,
        positions: (instance.connector == crate::connectors::homeassistant::ID)
            .then(|| server::reads_positions(instance)),
    })
}

/// The connector of an instance: `calendar-2` is a `calendar`.
pub(crate) fn connector_of(instance: &str) -> &str {
    match instance.rsplit_once('-') {
        Some((connector, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => connector,
        _ => instance,
    }
}

/// A change of the screen: `follow`, `connect`, `choose`, `sync` or `unfollow`.
///
/// # Errors
///
/// [`Error::Refused`] for a body that cannot be read or a source that is not
/// followed; errors of the memory, the history or the keychain.
pub(crate) fn change(
    gateway: &mut Gateway,
    action: &str,
    body: &[u8],
) -> Result<Option<SourcesChange>> {
    match action {
        "follow" => follow_calendar(gateway, body).map(Some),
        "connect" => connect_account(gateway, body).map(Some),
        "connect-server" => connect_server(gateway, body).map(Some),
        "choose-one" => {
            let body: ChooseOneBody = read(body)?;
            let kind = server_kind(gateway, &body.instance)?;
            let synced = server::choose(
                kind,
                gateway.vault(),
                &body.instance,
                &body.choice,
                &*secrets(),
            )?;
            let outcome = if synced.succeeded() {
                "synced"
            } else {
                "failed"
            };
            let code = failed_code(gateway, synced.succeeded())?;
            answer(gateway, outcome, code, Some(body.instance)).map(Some)
        }
        "positions" => {
            let body: PositionsBody = read(body)?;
            let synced =
                server::set_positions(gateway.vault(), &body.instance, body.on, &*secrets())?;
            let succeeded = synced
                .as_ref()
                .is_none_or(ipse_core::sync::Synced::succeeded);
            let outcome = match (body.on, succeeded) {
                (_, false) => "failed",
                (true, true) => "positions",
                (false, true) => "noPositions",
            };
            let code = failed_code(gateway, succeeded)?;
            answer(gateway, outcome, code, Some(body.instance)).map(Some)
        }
        "choose" => {
            let body: ChooseBody = read(body)?;
            let synced = account::choose(
                gateway.vault(),
                &body.instance,
                &body.collections,
                &*secrets(),
            )?;
            let outcome = if synced.succeeded() {
                "synced"
            } else {
                "failed"
            };
            let code = failed_code(gateway, synced.succeeded())?;
            answer(gateway, outcome, code, Some(body.instance)).map(Some)
        }
        "unfollow" => {
            let body: InstanceBody = read(body)?;
            let connector = Instances::load(gateway.vault().root())?
                .get(&body.instance)
                .map(|i| i.connector.clone());
            let instance = match connector.as_deref() {
                Some(connector) if account::is_account(connector) => {
                    account::disconnect(gateway.vault(), &body.instance, &*secrets())?
                }
                Some(connector) if server::kind_of(connector).is_some() => {
                    let kind = server_kind(gateway, &body.instance)?;
                    server::disconnect(kind, gateway.vault(), &body.instance, &*secrets())?
                }
                _ => unfollow(gateway.vault(), &body.instance, &*secrets())?,
            };
            answer(
                gateway,
                "unfollowed",
                Some(instance.name),
                Some(body.instance),
            )
            .map(Some)
        }
        _ => Ok(None),
    }
}

fn read<'a, T: Deserialize<'a>>(body: &'a [u8]) -> Result<T> {
    serde_json::from_slice(body)
        .map_err(|_| Error::Refused("The request could not be read.".to_owned()))
}

fn answer(
    gateway: &Gateway,
    outcome: &str,
    detail: Option<String>,
    source: Option<String>,
) -> Result<SourcesChange> {
    Ok(SourcesChange {
        outcome: outcome.to_owned(),
        detail,
        source,
        sources: view(gateway)?,
    })
}

/// Follows a calendar by its secret link, as `ipse calendar subscribe`.
fn follow_calendar(gateway: &mut Gateway, body: &[u8]) -> Result<SourcesChange> {
    let body: FollowBody = read(body)?;
    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    let vault = gateway.vault();
    match follow(vault, body.link.trim(), name, DEFAULT_EVERY, &*secrets()) {
        Ok(followed) => {
            let outcome = if followed.synced.succeeded() {
                "followed"
            } else {
                "kept"
            };
            answer(gateway, outcome, None, Some(followed.instance.id))
        }
        Err(NotFollowed::BadLink(_)) => answer(gateway, "bad_link", None, None),
        Err(NotFollowed::Already(name)) => answer(gateway, "already", Some(name), None),
        Err(NotFollowed::Failed(_)) => {
            // The run that failed is the last one logged; its code says why.
            let code = runs(vault.root(), 1)?
                .into_iter()
                .next()
                .and_then(|run| run.code);
            answer(gateway, "failed", code, None)
        }
        Err(NotFollowed::Other(Error::Refused(_))) => answer(gateway, "keychain", None, None),
        Err(NotFollowed::Other(error)) => Err(error),
    }
}

/// Connects a calendars and contacts account, as `ipse dav add`, without following
/// anything yet: the person chooses from what was found.
fn connect_account(gateway: &mut Gateway, body: &[u8]) -> Result<SourcesChange> {
    let body: ConnectBody = read(body)?;
    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    let vault = gateway.vault();
    match account::connect(
        vault,
        body.url.trim(),
        &body.user,
        &body.password,
        name,
        DEFAULT_EVERY,
        &*secrets(),
    ) {
        Ok(connected) => answer(gateway, "connected", None, Some(connected.instance.id)),
        Err(NotConnected::BadAddress(_)) => answer(gateway, "bad_address", None, None),
        Err(NotConnected::Already(name)) => answer(gateway, "already", Some(name), None),
        Err(NotConnected::Failed(_)) => {
            let code = failed_code(gateway, false)?;
            answer(gateway, "not_connected", code, None)
        }
        Err(NotConnected::Other(Error::Refused(_))) => answer(gateway, "keychain", None, None),
        Err(NotConnected::Other(error)) => Err(error),
    }
}

/// The server followed as `instance`.
fn server_kind(gateway: &Gateway, instance: &str) -> Result<&'static server::Kind> {
    Instances::load(gateway.vault().root())?
        .get(instance)
        .and_then(|i| server::kind_of(&i.connector))
        .ok_or_else(|| Error::Refused("This source is not followed.".to_owned()))
}

/// Connects a server, as `ipse homeassistant add` or `ipse jellyfin add`: follows its
/// only person at once, or lets the person choose among several.
fn connect_server(gateway: &mut Gateway, body: &[u8]) -> Result<SourcesChange> {
    let body: ConnectServerBody = read(body)?;
    let kind = server::kind_of(&body.connector)
        .ok_or_else(|| Error::Refused("Ipse does not connect such a server.".to_owned()))?;
    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    let vault = gateway.vault();
    let connected = match server::connect(
        kind,
        vault,
        body.url.trim(),
        &body.token,
        name,
        kind.every,
        &*secrets(),
    ) {
        Ok(connected) => connected,
        Err(ServerNotConnected::BadAddress(_)) => {
            return answer(gateway, "bad_address", None, None);
        }
        Err(ServerNotConnected::Already(name)) => {
            return answer(gateway, "already", Some(name), None);
        }
        Err(ServerNotConnected::Failed(_)) => {
            let code = failed_code(gateway, false)?;
            return answer(gateway, "not_connected", code, None);
        }
        Err(ServerNotConnected::Other(Error::Refused(_))) => {
            return answer(gateway, "keychain", None, None);
        }
        Err(ServerNotConnected::Other(error)) => return Err(error),
    };
    let id = connected.instance.id.clone();
    if let [only] = connected.found.as_slice() {
        let synced = server::choose(kind, vault, &id, &only.id, &*secrets())?;
        let outcome = if synced.succeeded() {
            "synced"
        } else {
            "failed"
        };
        let code = failed_code(gateway, synced.succeeded())?;
        return answer(gateway, outcome, code, Some(id));
    }
    answer(gateway, "connected", None, Some(id))
}

/// The error code of the last run, when it failed.
fn failed_code(gateway: &Gateway, succeeded: bool) -> Result<Option<String>> {
    if succeeded {
        return Ok(None);
    }
    Ok(runs(gateway.vault().root(), 1)?
        .into_iter()
        .next()
        .and_then(|run| run.code))
}

/// Syncs a followed source now, as `ipse sync`, for the interface's `POST` of `body`.
/// The gateway is held only to read what the sync needs and to answer: the network
/// part of the sync runs without it, so that the interface keeps answering.
///
/// # Errors
///
/// [`Error::Refused`] for a source that is not followed or a body that is not one;
/// errors of the memory, the journal, the history or the log of runs.
pub(super) fn sync_now(state: &State, body: &[u8]) -> Result<SourcesChange> {
    let body: InstanceBody = read(body)?;
    let id = body.instance;
    let vault = state
        .gateway
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .vault()
        .clone();
    let instances = Instances::load(vault.root())?;
    let instance = instances
        .get(&id)
        .ok_or_else(|| Error::Refused("This source is not followed.".to_owned()))?;
    let options = SyncOptions {
        command: connector_command()?,
        // What the connector says is shown in the interface, in the memory's language.
        language: vault.settings().language().code().to_owned(),
        full: false,
        now: Timestamp::now(),
    };
    let synced = {
        // One sync at a time, also against the scheduler's.
        let _syncing = state.syncing.lock().unwrap_or_else(PoisonError::into_inner);
        sync_instance(&vault, instance, &*secrets(), &options)?
    };
    let outcome = if synced.succeeded() {
        "synced"
    } else {
        "failed"
    };
    let gateway = state.gateway.lock().unwrap_or_else(PoisonError::into_inner);
    let code = failed_code(&gateway, synced.succeeded())?;
    answer(&gateway, outcome, code, Some(id))
}

/// `POST /api/sources/sign-in` and `/api/sources/sign-in-status`.
#[derive(Debug, Deserialize)]
struct SignInBody {
    /// `google` or `microsoft`.
    provider: String,
}

/// What became of a sign-in, by provider.
#[derive(Debug, Clone)]
enum SignInState {
    /// The person is on the provider's page: `id` tells this sign-in from a later one.
    Waiting { id: u64 },
    /// It ended: the outcome, its detail and the source connected.
    Ended {
        outcome: &'static str,
        detail: Option<String>,
        source: Option<String>,
    },
}

/// The sign-ins of this run of Ipse, by provider.
static SIGN_INS: std::sync::Mutex<std::collections::BTreeMap<&'static str, SignInState>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Numbers the sign-ins.
static SIGN_IN_IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Starts connecting a Google or Microsoft account (issue #271): opens the provider's
/// page in the person's browser, on this computer, and waits for it in the background.
/// The screen then asks [`sign_in_status`] until it ends. Answers `signing_in`, with
/// the page's address as detail in case the browser did not open; `not_here` when
/// Ipse runs on another machine (`ipse serve`), whose browser the person does not see;
/// `no_app` when this copy of Ipse was built without the provider's app.
///
/// # Errors
///
/// [`Error::Refused`] for a body that is not one; errors reading the sources.
pub(super) fn sign_in(state: &State, body: &[u8]) -> Result<SourcesChange> {
    let body: SignInBody = read(body)?;
    let provider = cloud::provider(&body.provider)
        .ok_or_else(|| Error::Refused("Ipse does not connect such an account.".to_owned()))?;
    let gateway = state.gateway.lock().unwrap_or_else(PoisonError::into_inner);
    if state.serving.is_some() {
        return answer(&gateway, "not_here", None, None);
    }
    let sign_in = match cloud_account::begin(provider) {
        Ok(sign_in) => sign_in,
        Err(NotSignedIn::NoApp) => return answer(&gateway, "no_app", None, None),
        Err(_) => return answer(&gateway, "failed", None, None),
    };
    let url = sign_in.url.clone();
    let vault = gateway.vault().clone();
    let french = vault.settings().language().code() == "fr";
    let wake = state.wake.clone();
    let id = SIGN_IN_IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    SIGN_INS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(provider.id, SignInState::Waiting { id });
    std::thread::spawn(move || {
        let (outcome, detail, source) = match sign_in.wait(SIGN_IN_WAIT, french) {
            Ok(signed) => {
                match cloud_account::connect(&vault, provider, &signed, DEFAULT_EVERY, &*secrets())
                {
                    Ok(connected) => ("connected", None, Some(connected.instance.id)),
                    Err(NotConnected::Already(name)) => ("already", Some(name), None),
                    Err(NotConnected::Failed(_)) => {
                        let code = runs(vault.root(), 1)
                            .ok()
                            .and_then(|r| r.into_iter().next())
                            .and_then(|run| run.code);
                        ("not_connected", code, None)
                    }
                    Err(NotConnected::Other(Error::Refused(_))) => ("keychain", None, None),
                    Err(_) => ("failed", None, None),
                }
            }
            Err(NotSignedIn::Cancelled) => ("cancelled", None, None),
            Err(NotSignedIn::TimedOut) => ("timed_out", None, None),
            Err(NotSignedIn::Refused(failure)) => {
                let code = serde_json::to_value(failure.code)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned));
                ("not_connected", code, None)
            }
            Err(_) => ("failed", None, None),
        };
        let mut sign_ins = SIGN_INS.lock().unwrap_or_else(PoisonError::into_inner);
        // A later sign-in to the same provider has the last word.
        if matches!(sign_ins.get(provider.id), Some(SignInState::Waiting { id: current }) if *current == id)
        {
            sign_ins.insert(
                provider.id,
                SignInState::Ended {
                    outcome,
                    detail,
                    source,
                },
            );
        }
        drop(sign_ins);
        if let Some(wake) = wake {
            let _ = wake.send(super::background::Wake::Changed);
        }
    });
    let _ = crate::ui::open_browser(&url);
    answer(&gateway, "signing_in", Some(url), None)
}

/// What became of the last sign-in to the provider: `signing_in` while the person is
/// on its page, then once how it ended (`connected`, `already`, `cancelled`,
/// `timed_out`, `not_connected`, `keychain`, `failed`); `idle` when there is none.
///
/// # Errors
///
/// [`Error::Refused`] for a body that is not one; errors reading the sources.
pub(super) fn sign_in_status(state: &State, body: &[u8]) -> Result<SourcesChange> {
    let body: SignInBody = read(body)?;
    let provider = cloud::provider(&body.provider)
        .ok_or_else(|| Error::Refused("Ipse does not connect such an account.".to_owned()))?;
    let ended = {
        let mut sign_ins = SIGN_INS.lock().unwrap_or_else(PoisonError::into_inner);
        match sign_ins.get(provider.id).cloned() {
            Some(SignInState::Waiting { .. }) => Some(("signing_in", None, None)),
            Some(SignInState::Ended {
                outcome,
                detail,
                source,
            }) => {
                sign_ins.remove(provider.id);
                Some((outcome, detail, source))
            }
            None => None,
        }
    };
    let gateway = state.gateway.lock().unwrap_or_else(PoisonError::into_inner);
    let (outcome, detail, source) = ended.unwrap_or(("idle", None, None));
    answer(&gateway, outcome, detail, source)
}

/// Imports the file at `path` (a copy of what the person picked, named `name`), as
/// `ipse import`; the copy is removed after.
///
/// # Errors
///
/// Errors of the memory, the journal, the history or the log of runs. A file Ipse
/// cannot read is an answer, not an error.
pub(crate) fn import(
    gateway: &mut Gateway,
    path: &Path,
    name: &str,
    connector: Option<&str>,
) -> Result<SourcesChange> {
    let result = match connector {
        // A community connector reads the files it says it reads, whatever their name.
        Some(connector) => {
            let language = gateway.vault().settings().language().code().to_owned();
            let result = crate::cmd::import::import_with_connector(
                gateway.vault(),
                path,
                connector,
                &language,
            );
            let _ = std::fs::remove_file(path);
            return match result {
                Ok(_) => answer(gateway, "imported", None, Some(connector.to_owned())),
                Err(Error::Refused(message)) => answer(gateway, "failed", Some(message), None),
                Err(error) => Err(error),
            };
        }
        None => crate::cmd::import::import_into(gateway.vault(), path),
    };
    let _ = std::fs::remove_file(path);
    match result {
        Ok(_) => {
            let instance = runs(gateway.vault().root(), 1)?
                .into_iter()
                .next()
                .map(|run| run.instance);
            answer(gateway, "imported", None, instance)
        }
        Err(Error::Refused(_)) if !importable(name) => answer(gateway, "not_supported", None, None),
        Err(Error::Refused(_)) => answer(gateway, "bad_file", extension(name), None),
        Err(error) => Err(error),
    }
}

/// The extension of `name`, in lower case.
pub(crate) fn extension(name: &str) -> Option<String> {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
}

/// Whether the screen imports a file named `name`.
pub(crate) fn importable(name: &str) -> bool {
    extension(name).is_some_and(|e| IMPORTABLE.contains(&e.as_str()))
}

/// Where an upload is written while it is imported: the system's temporary folder,
/// never the memory's.
pub(crate) fn upload_path(random: &str, name: &str) -> PathBuf {
    let extension = extension(name).unwrap_or_default();
    std::env::temp_dir().join(format!("ipse-import-{random}.{extension}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_files_ipse_reads_are_imported() {
        assert!(importable("contacts.vcf"));
        assert!(importable("Agenda.ICS"));
        assert!(importable("Timeline.json"));
        assert!(!importable("photo.jpg"));
        assert!(!importable("no-extension"));
        assert_eq!(connector_of("calendar-2"), "calendar");
        assert_eq!(connector_of("google-timeline"), "google-timeline");
        assert_eq!(connector_of("contacts"), "contacts");
        let path = upload_path("abc", "Timeline.json");
        assert!(path.starts_with(std::env::temp_dir()));
        assert!(path.to_string_lossy().ends_with("ipse-import-abc.json"));
    }
}
