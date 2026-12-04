//! `ipse connector add | list | remove`: community connectors (issue #331,
//! `docs/spec/connectors.md`, section 2, Q2), and what Sources does with them.
//!
//! A connector is installed from its folder: its manifest is checked as
//! `ipse check-connector` does, then the person sees its name, summary, rung and every
//! access it asks for before saying yes. What they approved is kept whole, and a
//! connector whose manifest changed since does not run until it is approved again.

use std::collections::BTreeMap;
use std::io::{BufRead as _, IsTerminal as _, Write as _};
use std::path::{Path, PathBuf};

use ipse_core::connector::{
    Community, Installed, Instance, Instances, SecretStore, SyncState, duration, read_manifest,
    secret_key,
};
use ipse_core::vault::{DateTime, Vault};
use ipse_core::{Error, Result};
use ipse_protocol::{FileAccess, Manifest, Mode, Secret};
use serde_json::{Map, Value};

use super::check_connector::{config, manifest_problems, secret_variable};
use crate::keychain::secrets;

/// A connector found in a folder, before the person installs it.
#[derive(Debug, Clone)]
pub(crate) struct Offer {
    /// Its manifest.
    pub(crate) manifest: Manifest,
    /// The folder it is in, absolute.
    pub(crate) folder: PathBuf,
    /// What is wrong in its manifest: it cannot be installed while there is any.
    pub(crate) problems: Vec<String>,
}

impl Offer {
    /// A short fingerprint of the manifest: the screen sends back the one it showed, so
    /// that a manifest changed in between is not installed unseen.
    pub(crate) fn fingerprint(&self) -> String {
        fingerprint(&self.manifest)
    }
}

/// A fingerprint of `manifest`: 16 hexadecimal characters.
pub(crate) fn fingerprint(manifest: &Manifest) -> String {
    let json = serde_json::to_vec(manifest).unwrap_or_default();
    blake3::hash(&json).to_hex()[..16].to_owned()
}

/// Reads the connector in `path` (its folder, or its `connector.toml`) and checks its
/// manifest.
///
/// # Errors
///
/// [`Error::Refused`] when there is no manifest there, or it is not valid TOML.
pub(crate) fn inspect(path: &Path) -> Result<Offer> {
    let (manifest, folder) = read_manifest(path)?;
    let problems = manifest_problems(&manifest);
    Ok(Offer {
        manifest,
        folder,
        problems,
    })
}

/// Installs `offer` in `vault`, as the person approved it. A connector that syncs gets
/// a source that syncs on its `default_every`, named after it, with `config` and the
/// `given` secrets (only those its manifest names) kept in the keychain. Returns that
/// source, if any.
///
/// # Errors
///
/// [`Error::Refused`] when the manifest has problems, or names a secret that was not
/// given; errors saving the lists or the keychain.
pub(crate) fn install(
    vault: &Vault,
    offer: &Offer,
    config: Map<String, Value>,
    given: &BTreeMap<String, String>,
    store: &dyn SecretStore,
) -> Result<Option<Instance>> {
    if !offer.problems.is_empty() {
        return Err(Error::Refused(format!(
            "This connector cannot be installed: {}",
            offer.problems.join(" ")
        )));
    }
    let manifest = &offer.manifest;
    let root = vault.root();
    let syncs = manifest.modes.contains(&Mode::Sync);
    if syncs
        && let Some(name) = manifest
            .access
            .secrets
            .iter()
            .find(|n| given.get(*n).is_none_or(|v| v.trim().is_empty()))
    {
        return Err(Error::Refused(format!(
            "Give its secret {name}: it is kept in your system's keychain."
        )));
    }
    let mut community = Community::load(root)?;
    community.add(Installed {
        folder: offer.folder.clone(),
        installed: DateTime::now(vault.settings().time_zone()).to_string(),
        manifest: manifest.clone(),
    })?;
    if !syncs {
        return Ok(None);
    }
    let mut instances = Instances::load(root)?;
    if let Some(existing) = instances
        .list()
        .iter()
        .find(|i| i.connector == manifest.id)
        .cloned()
    {
        // Installed again (a new version): its source stays, with new secrets if given.
        for name in &manifest.access.secrets {
            if let Some(value) = given.get(name).filter(|v| !v.trim().is_empty()) {
                store.set(
                    &secret_key(root, &existing.id, name),
                    &Secret::new(value.trim().to_owned()),
                )?;
            }
        }
        return Ok(Some(existing));
    }
    let every = manifest
        .sync
        .as_ref()
        .and_then(|s| duration(&s.default_every))
        .unwrap_or_else(|| jiff::SignedDuration::from_hours(1));
    let mut instance = instances.new_instance(&manifest.id, manifest.name.get("en"), every)?;
    instance.config = config;
    for name in &manifest.access.secrets {
        if let Some(value) = given.get(name) {
            store.set(
                &secret_key(root, &instance.id, name),
                &Secret::new(value.trim().to_owned()),
            )?;
        }
    }
    instances.add(instance.clone())?;
    Ok(Some(instance))
}

/// Removes the community connector `id` from `vault`, with its sources that sync and
/// their secrets. What it brought stays in the memory. Returns `false` when it was not
/// installed.
///
/// # Errors
///
/// Errors saving the lists or reaching the keychain.
pub(crate) fn uninstall(vault: &Vault, id: &str, store: &dyn SecretStore) -> Result<bool> {
    let root = vault.root();
    let mut community = Community::load(root)?;
    let Some(installed) = community.get(id).cloned() else {
        return Ok(false);
    };
    let mut instances = Instances::load(root)?;
    let sources: Vec<Instance> = instances
        .list()
        .iter()
        .filter(|i| i.connector == id)
        .cloned()
        .collect();
    for source in &sources {
        for name in &installed.manifest.access.secrets {
            store.delete(&secret_key(root, &source.id, name))?;
        }
        instances.remove(&source.id)?;
        SyncState::load(root)?.forget(&source.id)?;
    }
    community.remove(id)
}

/// The access a connector asks for, one line each, in English.
pub(crate) fn access_lines(manifest: &Manifest) -> Vec<String> {
    let access = &manifest.access;
    let network = if access.network.is_empty() {
        "Network: none.".to_owned()
    } else if access.network.iter().any(|h| h == "*") {
        format!(
            "Network: the address you give it{}.",
            if access.network.len() > 1 {
                format!(", and {}", hosts(&access.network))
            } else {
                String::new()
            }
        )
    } else {
        format!("Network: {}.", hosts(&access.network))
    };
    let files = match access.files {
        FileAccess::None => "Files: none.".to_owned(),
        FileAccess::Picked => "Files: only those you give it.".to_owned(),
    };
    let secrets = if access.secrets.is_empty() {
        "Secrets: none.".to_owned()
    } else {
        format!(
            "Secrets kept in your keychain for it: {}.",
            access.secrets.join(", ")
        )
    };
    vec![
        network,
        files,
        secrets,
        format!(
            "What it brings: {}, in the category {}.",
            manifest.kinds.join(", "),
            manifest.category
        ),
    ]
}

fn hosts(hosts: &[String]) -> String {
    hosts
        .iter()
        .filter(|h| *h != "*")
        .cloned()
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a rung means (decision 0008).
pub(crate) fn rung_text(rung: u8) -> &'static str {
    match rung {
        1 => "an official API",
        2 => "this device",
        3 => "a relay",
        _ => "a file you export",
    }
}

fn open(vault: Option<PathBuf>) -> Result<Vault> {
    Vault::open(&vault.unwrap_or_else(|| PathBuf::from(".")))
}

/// `ipse connector add <folder>`: shows what the connector asks for and installs it
/// once the person says yes (`yes` skips the question, for scripts).
pub(crate) fn add(
    path: &Path,
    yes: bool,
    settings: &[String],
    vault: Option<PathBuf>,
) -> Result<()> {
    let vault = open(vault)?;
    let offer = inspect(path)?;
    let manifest = &offer.manifest;
    if !offer.problems.is_empty() {
        for problem in &offer.problems {
            println!("  ✗ {problem}");
        }
        return Err(Error::Refused(
            "This connector cannot be installed: its manifest must be fixed first.".to_owned(),
        ));
    }
    println!(
        "{} {} ({}), a community connector: written by someone else, not reviewed by Ipse.",
        manifest.name.get("en"),
        manifest.version,
        manifest.id
    );
    println!("{}", manifest.summary.get("en"));
    println!(
        "It reads from {} (rung {}). It can access:",
        rung_text(manifest.rung),
        manifest.rung
    );
    for line in access_lines(manifest) {
        println!("  · {line}");
    }
    println!("From {}.", offer.folder.display());
    if !yes && !ask("Install it? [y/N] ")? {
        println!("Not installed.");
        return Ok(());
    }
    let mut given = BTreeMap::new();
    if manifest.modes.contains(&Mode::Sync) {
        for name in &manifest.access.secrets {
            let value = match std::env::var(secret_variable(name)) {
                Ok(value) if !value.trim().is_empty() => value,
                _ if !yes && std::io::stdin().is_terminal() => {
                    prompt(&format!("Its secret {name} (kept in your keychain): "))?
                }
                _ => {
                    return Err(Error::Refused(format!(
                        "Give its secret {name} in {}.",
                        secret_variable(name)
                    )));
                }
            };
            given.insert(name.clone(), value);
        }
    }
    let store = secrets();
    let source = install(&vault, &offer, config(settings)?, &given, &*store)?;
    println!("Installed {}.", manifest.id);
    if manifest.modes.contains(&Mode::Import) {
        println!(
            "Import a file with it: `ipse import <file> --connector {}`.",
            manifest.id
        );
    }
    if let Some(source) = source {
        println!(
            "It syncs on its own as {} ({}); `ipse sync` runs it now.",
            source.name, source.id
        );
    }
    Ok(())
}

/// `ipse connector list`.
pub(crate) fn list(vault: Option<PathBuf>) -> Result<()> {
    let vault = open(vault)?;
    let community = Community::load(vault.root())?;
    if community.list().is_empty() {
        println!("No community connector installed. `ipse connector add <folder>` installs one.");
        return Ok(());
    }
    for installed in community.list() {
        let manifest = &installed.manifest;
        let modes: Vec<&str> = manifest
            .modes
            .iter()
            .map(|m| match m {
                Mode::Import => "import",
                Mode::Sync => "sync",
                Mode::Watch => "watch",
            })
            .collect();
        let state = match installed.check() {
            Ok(_) => String::new(),
            Err(e) => format!(" — {e}"),
        };
        println!(
            "{} {} — {} ({}), community, from {}{state}",
            manifest.id,
            manifest.version,
            manifest.name.get("en"),
            modes.join(", "),
            installed.folder.display()
        );
    }
    Ok(())
}

/// `ipse connector remove <id>`.
pub(crate) fn remove(id: &str, vault: Option<PathBuf>) -> Result<()> {
    let vault = open(vault)?;
    if uninstall(&vault, id, &*secrets())? {
        println!("Removed {id}. What it brought stays in your memory.");
        Ok(())
    } else {
        Err(Error::Refused(format!(
            "No connector {id} is installed: `ipse connector list` shows those that are."
        )))
    }
}

/// Asks a yes or no question on the terminal: yes only for `y` or `yes`.
fn ask(question: &str) -> Result<bool> {
    let answer = prompt(question)?;
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

fn prompt(question: &str) -> Result<String> {
    print!("{question}");
    let io = |source| Error::Io {
        action: "read",
        path: PathBuf::from("standard input"),
        source,
    };
    std::io::stdout().flush().map_err(io)?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).map_err(io)?;
    Ok(line.trim().to_owned())
}
