//! `ipse check-connector`: the conformance test of the connector kit (issue #330,
//! `docs/spec/connectors.md`, section 8).
//!
//! Someone writing a connector, in any language, runs it here as the core would: Ipse
//! reads its manifest and says what is wrong in it, starts it with the same clean
//! environment and timeouts on a throwaway memory, turns what it sent into files, then
//! runs it a second time to show that nothing comes in twice. Fails when something
//! must be fixed, so that a connector's own CI can run it.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use ipse_core::connector::{Launch, Outcome, Report, run_session};
use ipse_core::journal::Journal;
use ipse_core::materialize::{
    PHOTOS, PRESENCE, VISIT, WATCHED, calendar_to_events, contacts_to_people, home_to_vault,
    location_to_vault, photos_to_vault, watching_to_vault,
};
use ipse_core::vault::{Language, Settings, Source, Vault};
use ipse_core::{Error, Result};
use ipse_protocol::{FileAccess, Manifest, Mode, Op, Secret};
use serde_json::{Map, Value};

/// The connectors built into Ipse: a community connector takes another id.
const BUILT_IN: [&str; 9] = [
    "calendar",
    "contacts",
    "dav",
    "google",
    "homeassistant",
    "immich",
    "jellyfin",
    "microsoft",
    "timeline",
];

/// The record kinds the core turns into files today. Others stay in the journal until
/// the core learns them.
pub(crate) const MADE_INTO_FILES: [&str; 8] = [
    "calendar.event",
    "contact.card",
    "location.visit",
    "location.points",
    "location.place",
    "home.presence",
    "media.watched",
    "photos.person",
];

/// The time zone of the throwaway memory.
const TIME_ZONE: &str = "Europe/Paris";

/// What to run: the arguments of `ipse check-connector`.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct Options {
    /// Its manifest, `connector.toml`
    pub(crate) manifest: PathBuf,
    /// A file to give it, for an import (repeat for several)
    #[arg(long = "file", value_name = "FILE")]
    pub(crate) files: Vec<PathBuf>,
    /// A setting, as name=value (repeat for several); secrets come from `IPSE_SECRET_<NAME>`
    #[arg(long = "config", value_name = "NAME=VALUE")]
    pub(crate) config: Vec<String>,
    /// Run it in mode sync, instead of importing the files
    #[arg(long)]
    pub(crate) sync: bool,
    /// Keep the memory it made in this new folder, to open it with `ipse ui`
    #[arg(long, value_name = "FOLDER")]
    pub(crate) keep: Option<PathBuf>,
}

/// Runs the check and prints what it found. Fails when the connector must be fixed.
pub(crate) fn run(options: &Options) -> Result<()> {
    let text = std::fs::read_to_string(&options.manifest).map_err(|source| Error::Io {
        action: "read",
        path: options.manifest.clone(),
        source,
    })?;
    let manifest: Manifest = toml::from_str(&text).map_err(|e| {
        Error::Refused(format!(
            "{} is not a valid manifest: {}",
            options.manifest.display(),
            e.message()
        ))
    })?;
    let mut problems = manifest_problems(&manifest);
    println!(
        "Manifest: {} {} (rung {}, {})",
        manifest.id,
        manifest.version,
        manifest.rung,
        manifest
            .modes
            .iter()
            .map(|m| mode_name(*m))
            .collect::<Vec<_>>()
            .join(", ")
    );
    for problem in &problems {
        println!("  ✗ {problem}");
    }
    if !problems.is_empty() {
        return Err(Error::Refused(
            "Fix the manifest first: Ipse would not install this connector.".to_owned(),
        ));
    }

    let launch = launch(&manifest, options)?;

    let memory = Memory::new(options.keep.as_deref())?;
    let checked = check_in(&memory.root, &manifest, &launch);
    let kept = memory.finish();
    let found = checked?;
    problems.extend(found);
    if let Some(folder) = kept {
        println!(
            "The memory it made is in {}: open it with `ipse ui --vault {}`.",
            folder.display(),
            folder.display()
        );
    }
    if problems.is_empty() {
        println!("The connector follows the protocol.");
        Ok(())
    } else {
        Err(Error::Refused(format!(
            "The connector must be fixed: {} {}.",
            problems.len(),
            if problems.len() == 1 {
                "problem"
            } else {
                "problems"
            }
        )))
    }
}

/// How to start the connector for the check, as the core would.
fn launch(manifest: &Manifest, options: &Options) -> Result<Launch> {
    let mode = if options.sync {
        Mode::Sync
    } else {
        Mode::Import
    };
    if !manifest.modes.contains(&mode) {
        return Err(Error::Refused(format!(
            "The manifest does not list the mode {}: Ipse would never run it that way.",
            mode_name(mode)
        )));
    }
    if mode == Mode::Import && options.files.is_empty() {
        return Err(Error::Refused(
            "Give it a file to import with --file, or check its sync with --sync.".to_owned(),
        ));
    }
    let folder = manifest_folder(&options.manifest)?;
    let mut launch = Launch::new(
        command(&manifest.command, &folder),
        &manifest.id,
        "en",
        TIME_ZONE,
    );
    launch.mode = mode;
    launch.kinds = Some(manifest.kinds.clone());
    launch.config = config(&options.config)?;
    launch.working_dir = Some(folder);
    launch.files = options
        .files
        .iter()
        .map(|f| {
            std::fs::canonicalize(f)
                .ok()
                .filter(|p| p.is_file())
                .ok_or_else(|| Error::Refused(format!("{} is not a file.", f.display())))
        })
        .collect::<Result<_>>()?;
    let (secrets, missing) = secrets(&manifest.access.secrets);
    launch.secrets = secrets;
    for name in missing {
        println!(
            "  · No secret {name}: set {} to give one.",
            secret_variable(&name)
        );
    }
    Ok(launch)
}

/// Runs the connector twice on the memory in `root` and prints what happened; returns
/// what must be fixed.
fn check_in(root: &Path, manifest: &Manifest, launch: &Launch) -> Result<Vec<String>> {
    let vault = Vault::init(
        root,
        "Alex Martin",
        Settings::new(Language::En, TIME_ZONE)
            .ok_or_else(|| Error::Refused("Unknown time zone.".to_owned()))?,
    )?;
    let mut problems = Vec::new();
    let mut journal = Journal::new(vault.root());

    let first = run_session(&mut journal, launch)?;
    println!(
        "First run ({}): {}",
        mode_name(launch.mode),
        outcome_text(&first)
    );
    problems.extend(report_problems(&first));
    let counts = counts(&journal, &manifest.id)?;
    for (kind, n) in &counts {
        let note = if MADE_INTO_FILES.contains(&kind.as_str()) {
            ""
        } else {
            " (kept in the journal: Ipse does not make files from this kind yet)"
        };
        println!("  {kind}: {n}{note}");
    }
    for kind in &manifest.kinds {
        if !counts.contains_key(kind) {
            println!("  · Nothing of the kind {kind}, which the manifest declares.");
        }
    }
    let files = make_files(&vault, &journal, &manifest.id, &manifest.kinds)?;
    if !files.is_empty() {
        let list: Vec<String> = files.iter().map(|(f, n)| format!("{f}/ {n}")).collect();
        println!("Files Ipse made from it: {}", list.join(", "));
    }
    if !matches!(first.outcome, Outcome::Done(_)) {
        for problem in &problems {
            println!("  ✗ {problem}");
        }
        return Ok(problems);
    }

    let second = run_session(&mut journal, launch)?;
    let again = match launch.mode {
        Mode::Sync => "Second run, from its cursor",
        _ => "Second run, on the same files",
    };
    println!("{again}: {}", outcome_text(&second));
    problems.extend(report_problems(&second));
    if matches!(second.outcome, Outcome::Done(_)) && second.written > 0 {
        let line = format!(
            "{} records came in again: each item needs the same external_id every time, and the same data when it did not change.",
            second.written
        );
        // Observations have no identity: they may come again only if the source has new ones.
        if counts_observations(&journal, &manifest.id)? > 0 || launch.mode == Mode::Sync {
            println!("  · {line} (fine if the source really changed)");
        } else {
            problems.push(line);
        }
    }
    for problem in &problems {
        println!("  ✗ {problem}");
    }
    Ok(problems)
}

/// What is wrong in a manifest, in words for its author.
pub(crate) fn manifest_problems(manifest: &Manifest) -> Vec<String> {
    let mut problems = Vec::new();
    if manifest.protocol != ipse_protocol::PROTOCOL_VERSION {
        problems.push(format!(
            "protocol is {}: Ipse speaks protocol {}.",
            manifest.protocol,
            ipse_protocol::PROTOCOL_VERSION
        ));
    }
    let id_ok = !manifest.id.is_empty()
        && manifest.id.len() <= 40
        && manifest
            .id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !id_ok {
        problems.push("id must be 1 to 40 of a-z, 0-9 and -.".to_owned());
    }
    if BUILT_IN.contains(&manifest.id.as_str()) {
        problems.push(format!(
            "id {} is a connector built into Ipse: take another.",
            manifest.id
        ));
    }
    if !has_english(&manifest.name) {
        problems.push("name needs an English text.".to_owned());
    }
    if !has_english(&manifest.summary) {
        problems
            .push("summary needs an English text: one sentence shown to the person.".to_owned());
    }
    if manifest.version.trim().is_empty() {
        problems.push("version is empty.".to_owned());
    }
    if manifest.command.first().is_none_or(|c| c.trim().is_empty()) {
        problems.push("command is empty: say how to start the connector.".to_owned());
    }
    if manifest.modes.is_empty() {
        problems.push("modes is empty: import, sync or both.".to_owned());
    }
    if manifest.modes.contains(&Mode::Watch) {
        problems.push("mode watch is not run by Ipse yet: use import or sync.".to_owned());
    }
    if !(1..=4).contains(&manifest.rung) {
        problems.push("rung must be 1, 2, 3 or 4 (decision 0008).".to_owned());
    }
    if manifest.kinds.is_empty() {
        problems.push("kinds is empty: list the record kinds it sends.".to_owned());
    }
    for kind in &manifest.kinds {
        if !is_kind(kind) {
            problems.push(format!(
                "kind {kind:?} must read <domain>.<type>, in a-z, 0-9 and _."
            ));
        }
    }
    if !ipse_core::rights::CATEGORIES
        .iter()
        .any(|(name, _)| *name == manifest.category)
    {
        let names: Vec<&str> = ipse_core::rights::CATEGORIES.iter().map(|c| c.0).collect();
        problems.push(format!(
            "category {:?} is not one of {}.",
            manifest.category,
            names.join(", ")
        ));
    }
    let imports = manifest.modes.contains(&Mode::Import);
    if imports && manifest.access.files != FileAccess::Picked {
        problems.push("mode import needs access.files = \"picked\".".to_owned());
    }
    if !imports && manifest.access.files != FileAccess::None {
        problems.push(
            "access.files must be \"none\" when it does not import: it reads no file.".to_owned(),
        );
    }
    for host in &manifest.access.network {
        let host_ok = host == "*"
            || (!host.is_empty()
                && host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-'));
        if !host_ok {
            problems.push(format!(
                "access.network: {host:?} must be a host name alone, like api.example.org, or \"*\"."
            ));
        }
    }
    if manifest.modes.contains(&Mode::Sync) {
        match &manifest.sync {
            Some(sync) if ipse_core::connector::duration(&sync.default_every).is_some() => {}
            Some(sync) => problems.push(format!(
                "sync.default_every {:?} must be a duration, like 15m or 1h.",
                sync.default_every
            )),
            None => problems.push(
                "mode sync needs a [sync] table with default_every, like \"15m\".".to_owned(),
            ),
        }
    }
    problems
}

/// True for `<domain>.<type>`: two parts or more, each of a-z, 0-9 and `_`.
fn is_kind(kind: &str) -> bool {
    let parts: Vec<&str> = kind.split('.').collect();
    parts.len() >= 2
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
}

fn has_english(text: &ipse_protocol::Localized) -> bool {
    match text {
        ipse_protocol::Localized::Plain(t) => !t.trim().is_empty(),
        ipse_protocol::Localized::ByLanguage(t) => {
            t.get("en").is_some_and(|t| !t.trim().is_empty())
        }
    }
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Import => "import",
        Mode::Sync => "sync",
        Mode::Watch => "watch",
    }
}

/// The folder of the manifest, where the connector starts.
fn manifest_folder(manifest: &Path) -> Result<PathBuf> {
    let absolute = std::fs::canonicalize(manifest).map_err(|source| Error::Io {
        action: "read",
        path: manifest.to_owned(),
        source,
    })?;
    Ok(absolute
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_owned))
}

/// The manifest's command, its program found beside the manifest when it names a
/// relative path (`./connector`), else on the `PATH` (`python3`).
fn command(command: &[String], folder: &Path) -> Vec<String> {
    let mut command = command.to_vec();
    if let Some(program) = command.first_mut() {
        let path = Path::new(program.as_str());
        if path.is_relative() && path.components().count() > 1 {
            *program = folder.join(path).to_string_lossy().into_owned();
        }
    }
    command
}

/// Settings given as `name=value`: `true` and `false` are booleans, the rest text.
pub(crate) fn config(pairs: &[String]) -> Result<Map<String, Value>> {
    let mut config = Map::new();
    for pair in pairs {
        let (name, value) = pair
            .split_once('=')
            .ok_or_else(|| Error::Refused(format!("--config {pair:?} must read name=value.")))?;
        let value = match value {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            text => Value::String(text.to_owned()),
        };
        config.insert(name.trim().to_owned(), value);
    }
    Ok(config)
}

/// The environment variable holding the secret `name`: `IPSE_SECRET_API_KEY` for
/// `api-key`.
pub(crate) fn secret_variable(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("IPSE_SECRET_{name}")
}

/// The secrets found in the environment, and the names of those that are not.
fn secrets(names: &[String]) -> (BTreeMap<String, Secret>, Vec<String>) {
    let mut found = BTreeMap::new();
    let mut missing = Vec::new();
    for name in names {
        match std::env::var(secret_variable(name)) {
            Ok(value) if !value.is_empty() => {
                found.insert(name.clone(), Secret::new(value));
            }
            _ => missing.push(name.clone()),
        }
    }
    (found, missing)
}

/// How a session ended, in a few words.
fn outcome_text(report: &Report) -> String {
    let counts = format!("{} written, {} rejected", report.written, report.rejected);
    match &report.outcome {
        Outcome::Done(summary) => format!(
            "done, {counts}{}",
            if summary.complete { ", complete" } else { "" }
        ),
        Outcome::Failed { code, message, .. } => {
            format!("it reported {code:?}: {message} ({counts})")
        }
        Outcome::Needs { what, message, .. } => {
            format!("it needs the person ({what:?}): {message} ({counts})")
        }
        Outcome::Stopped(reason) => format!("stopped, {reason} ({counts})"),
    }
}

/// What must be fixed after one session.
fn report_problems(report: &Report) -> Vec<String> {
    let mut problems = Vec::new();
    if report.rejected > 0 {
        problems.push(format!(
            "{} records were rejected: a kind the manifest does not declare, or a missing field (docs/spec/journal.md, section 3).",
            report.rejected
        ));
    }
    match &report.outcome {
        Outcome::Done(_) => return problems,
        Outcome::Stopped(reason) => problems.push(format!("Ipse stopped it: {reason}.")),
        Outcome::Failed { code, .. } => problems.push(format!(
            "It ended with the error {code:?} instead of done: on its sample data, it should finish."
        )),
        Outcome::Needs { what, .. } => problems.push(format!(
            "It asked for the person ({what:?}) instead of finishing: give it what it needs with --file, --config or IPSE_SECRET_<NAME>."
        )),
    }
    if !report.diagnostics.is_empty() {
        println!("  Its last lines on standard error:");
        for line in report.diagnostics.iter().rev().take(10).rev() {
            println!("    {line}");
        }
    }
    problems
}

/// Records of the source in the journal, by kind.
fn counts(journal: &Journal, source: &str) -> Result<BTreeMap<String, u64>> {
    let mut counts = BTreeMap::new();
    for record in journal.read(source, None)? {
        *counts.entry(record?.kind).or_insert(0) += 1;
    }
    Ok(counts)
}

/// Observations of the source in the journal.
fn counts_observations(journal: &Journal, source: &str) -> Result<u64> {
    let mut n = 0;
    for record in journal.read(source, None)? {
        if record?.op == Op::Observe {
            n += 1;
        }
    }
    Ok(n)
}

/// Turns what the connector sent into files, as an import or a sync does, and returns
/// how many Markdown files each top folder of the memory gained.
fn make_files(
    vault: &Vault,
    journal: &Journal,
    source: &str,
    kinds: &[String],
) -> Result<BTreeMap<String, u64>> {
    let before = markdown_files(vault.root());
    let has = |kind: &str| kinds.iter().any(|k| k == kind);
    let history = vault.history()?;
    let mut change = history.change(Source::Connector(source.to_owned()))?;
    if has("calendar.event") {
        calendar_to_events(vault, journal, source, &mut change, jiff::Timestamp::now())?;
    }
    if has("contact.card") {
        contacts_to_people(vault, journal, source, &mut change)?;
    }
    if has(PRESENCE) {
        home_to_vault(vault, journal, source, &mut change)?;
    }
    if has(WATCHED) {
        watching_to_vault(vault, journal, source, &mut change)?;
    }
    if has(PHOTOS) {
        photos_to_vault(vault, journal, source, &mut change)?;
    }
    if has(VISIT) || has("location.points") || has("location.place") {
        location_to_vault(vault, journal, source, &mut change)?;
    }
    change.commit(&format!("Check connector {source}"))?;
    let after = markdown_files(vault.root());
    Ok(after
        .into_iter()
        .filter_map(|(folder, n)| {
            let gained = n.saturating_sub(before.get(&folder).copied().unwrap_or(0));
            (gained > 0).then_some((folder, gained))
        })
        .collect())
}

/// Markdown files of the memory, by top folder; Ipse's own folders left out.
fn markdown_files(root: &Path) -> BTreeMap<String, u64> {
    let mut counts = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return counts;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !entry.path().is_dir() {
            continue;
        }
        let n = count_markdown(&entry.path());
        if n > 0 {
            counts.insert(name, n);
        }
    }
    counts
}

fn count_markdown(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| {
            let path = e.path();
            if path.is_dir() {
                count_markdown(&path)
            } else {
                u64::from(path.extension().is_some_and(|x| x == "md"))
            }
        })
        .sum()
}

/// The throwaway memory of a check: removed at the end unless the author keeps it.
struct Memory {
    root: PathBuf,
    keep: bool,
}

impl Memory {
    fn new(keep: Option<&Path>) -> Result<Self> {
        if let Some(folder) = keep {
            if folder.exists() {
                return Err(Error::Refused(format!(
                    "{} already exists: --keep makes a new folder.",
                    folder.display()
                )));
            }
            return Ok(Self {
                root: folder.to_owned(),
                keep: true,
            });
        }
        let mut bytes = [0_u8; 8];
        getrandom::fill(&mut bytes).map_err(|e| Error::Refused(e.to_string()))?;
        let name = bytes.iter().fold(String::new(), |mut name, b| {
            let _ = write!(name, "{b:02x}");
            name
        });
        Ok(Self {
            root: std::env::temp_dir().join(format!("ipse-check-{name}")),
            keep: false,
        })
    }

    /// Removes the memory unless it is kept; returns its folder when kept.
    fn finish(self) -> Option<PathBuf> {
        if self.keep {
            return Some(self.root);
        }
        // Left in the system's temporary folder if it cannot be removed.
        let _ = std::fs::remove_dir_all(&self.root);
        None
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn manifest(text: &str) -> Manifest {
        toml::from_str(text).unwrap()
    }

    const GOOD: &str = r#"
protocol = 1
id = "csv-events"
name = { en = "Events from a spreadsheet", fr = "Événements d'un tableur" }
summary = "Your events, from a .csv file."
version = "0.1.0"
command = ["python3", "connector.py"]
modes = ["import"]
rung = 4
kinds = ["calendar.event"]
category = "agenda"

[access]
network = []
files = "picked"
secrets = []
"#;

    #[test]
    fn a_good_manifest_has_no_problem() {
        assert_eq!(manifest_problems(&manifest(GOOD)), Vec::<String>::new());
    }

    #[test]
    fn every_mistake_is_named() {
        let bad = GOOD
            .replace("id = \"csv-events\"", "id = \"calendar\"")
            .replace("rung = 4", "rung = 7")
            .replace("\"calendar.event\"", "\"Events\"")
            .replace("\"agenda\"", "\"music\"")
            .replace("files = \"picked\"", "files = \"none\"")
            .replace("modes = [\"import\"]", "modes = [\"import\", \"sync\"]");
        let problems = manifest_problems(&manifest(&bad));
        for words in [
            "built into Ipse",
            "rung",
            "kind \"Events\"",
            "category \"music\"",
            "access.files",
            "[sync]",
        ] {
            assert!(
                problems.iter().any(|p| p.contains(words)),
                "nothing says {words:?} in {problems:?}"
            );
        }
    }

    #[test]
    fn kinds_read_domain_dot_type() {
        assert!(is_kind("calendar.event"));
        assert!(is_kind("media.listened"));
        assert!(!is_kind("calendar"));
        assert!(!is_kind("Calendar.Event"));
        assert!(!is_kind("calendar."));
    }

    #[test]
    fn a_relative_program_starts_beside_the_manifest() {
        let folder = Path::new("/kit/mine");
        assert_eq!(
            command(&["./run".into(), "x".into()], folder)[0],
            folder.join("./run").to_string_lossy()
        );
        assert_eq!(command(&["python3".into()], folder)[0], "python3");
    }

    #[test]
    fn settings_and_secret_names() {
        let config = config(&["user=alex".into(), "loved=true".into()]).unwrap();
        assert_eq!(config["user"], Value::String("alex".into()));
        assert_eq!(config["loved"], Value::Bool(true));
        assert!(super::config(&["nothing".into()]).is_err());
        assert_eq!(secret_variable("api-key"), "IPSE_SECRET_API_KEY");
    }
}
