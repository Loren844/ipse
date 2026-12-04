//! Community connectors the person installed (issue #331, `docs/spec/connectors.md`,
//! section 2, Q2): a connector written by someone else, in its own folder on this
//! computer, run like a built-in one once the person saw what it can access and said
//! yes.
//!
//! What the person approved is kept whole: the manifest as it was read when they said
//! yes. Before each run the manifest is read again, and a connector whose manifest
//! changed since (a new host, a new secret, another command) does not run until it is
//! installed again, so that an access the person did not see is never granted.
//!
//! The list is in `.ipse/connectors/installed.json`, left out of the vault's history:
//! it names folders of this computer. Removing a connector leaves what it brought in
//! the memory.

use std::path::{Path, PathBuf};

use ipse_protocol::{Manifest, Mode};
use serde::{Deserialize, Serialize};

use super::Launch;
use crate::vault::write_atomic;
use crate::{Error, Result};

/// The connectors the person installed, relative to the vault's folder.
pub const INSTALLED_FILE: &str = ".ipse/connectors/installed.json";

/// The name of a connector's manifest in its folder.
pub const MANIFEST_FILE: &str = "connector.toml";

/// A community connector the person installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    /// The folder of its manifest, where it starts.
    pub folder: PathBuf,
    /// When the person installed it: RFC 3339.
    pub installed: String,
    /// Its manifest as the person approved it.
    pub manifest: Manifest,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    connector: Vec<Installed>,
}

/// The community connectors of one vault.
#[derive(Debug, Clone)]
pub struct Community {
    path: PathBuf,
    list: Vec<Installed>,
}

impl Community {
    /// Reads the connectors installed in the vault in `root`. No file means none.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when the file cannot be read; [`Error::Invalid`] when it is not
    /// valid.
    pub fn load(root: &Path) -> Result<Self> {
        let path = root.join(INSTALLED_FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    path,
                    list: Vec::new(),
                });
            }
            Err(source) => {
                return Err(Error::Io {
                    action: "read",
                    path,
                    source,
                });
            }
        };
        let file: File = serde_json::from_str(&text).map_err(|_| Error::Invalid {
            path: path.clone(),
            line: None,
            problem: "the list of installed connectors is not valid JSON".to_owned(),
        })?;
        Ok(Self {
            path,
            list: file.connector,
        })
    }

    /// The installed connectors, in the order they were installed.
    #[must_use]
    pub fn list(&self) -> &[Installed] {
        &self.list
    }

    /// The installed connector `id`.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Installed> {
        self.list.iter().find(|c| c.manifest.id == id)
    }

    /// Adds `installed`, replacing the connector of the same id (a new version, or the
    /// same one approved again), and saves.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when the list cannot be saved.
    pub fn add(&mut self, installed: Installed) -> Result<()> {
        match self
            .list
            .iter_mut()
            .find(|c| c.manifest.id == installed.manifest.id)
        {
            Some(old) => *old = installed,
            None => self.list.push(installed),
        }
        self.save()
    }

    /// Removes the connector `id` and saves; what it brought stays in the memory.
    /// Returns `false` when there is none.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when the list cannot be saved.
    pub fn remove(&mut self, id: &str) -> Result<bool> {
        let before = self.list.len();
        self.list.retain(|c| c.manifest.id != id);
        if self.list.len() == before {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    fn save(&self) -> Result<()> {
        let file = File {
            connector: self.list.clone(),
        };
        let text = serde_json::to_vec_pretty(&file).map_err(|e| Error::Invalid {
            path: self.path.clone(),
            line: None,
            problem: format!("the list of installed connectors cannot be written: {e}"),
        })?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|source| Error::Io {
                action: "create",
                path: dir.to_owned(),
                source,
            })?;
        }
        write_atomic(&self.path, &text)
    }
}

/// Reads the manifest at `path`: a connector's folder, or its `connector.toml`.
/// Returns it with the folder it is in, made absolute.
///
/// # Errors
///
/// [`Error::Refused`] when there is no manifest there or it is not valid, saying why.
pub fn read_manifest(path: &Path) -> Result<(Manifest, PathBuf)> {
    let file = if path.is_dir() {
        path.join(MANIFEST_FILE)
    } else {
        path.to_owned()
    };
    let text = std::fs::read_to_string(&file).map_err(|_| {
        Error::Refused(format!(
            "No connector here: {} has no {MANIFEST_FILE}.",
            path.display()
        ))
    })?;
    let manifest: Manifest = toml::from_str(&text).map_err(|e| {
        Error::Refused(format!(
            "{} is not a valid manifest: {}",
            file.display(),
            e.message()
        ))
    })?;
    let folder = std::fs::canonicalize(&file)
        .ok()
        .and_then(|f| f.parent().map(Path::to_owned))
        .ok_or_else(|| Error::Refused(format!("{} cannot be read.", file.display())))?;
    Ok((manifest, folder))
}

/// The manifest's command, its program found in `folder` when it names a relative path
/// (`./connector`), else on the `PATH` (`python3`).
#[must_use]
pub fn command_in(command: &[String], folder: &Path) -> Vec<String> {
    let mut command = command.to_vec();
    if let Some(program) = command.first_mut() {
        let path = Path::new(program.as_str());
        if path.is_relative() && path.components().count() > 1 {
            *program = folder.join(path).to_string_lossy().into_owned();
        }
    }
    command
}

impl Installed {
    /// Its manifest as it is now, when it is still the one the person approved.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] when the folder or its manifest is gone, or the manifest
    /// changed since the person approved it: they install it again to see what it
    /// asks for now.
    pub fn check(&self) -> Result<&Manifest> {
        let (now, _) = read_manifest(&self.folder).map_err(|_| {
            Error::Refused(format!(
                "The connector {} is no longer in {}: install it again from where it is now.",
                self.manifest.id,
                self.folder.display()
            ))
        })?;
        if now != self.manifest {
            return Err(Error::Refused(format!(
                "The connector {} changed since you installed it: install it again to see what it asks for now. Until then it does not run.",
                self.manifest.id
            )));
        }
        Ok(&self.manifest)
    }

    /// Why it does not run now, as a word for the interface: `missing` when its folder
    /// or manifest is gone, `changed` when its manifest changed since the person
    /// approved it. `None` when it runs.
    #[must_use]
    pub fn problem(&self) -> Option<&'static str> {
        match read_manifest(&self.folder) {
            Err(_) => Some("missing"),
            Ok((now, _)) if now != self.manifest => Some("changed"),
            Ok(_) => None,
        }
    }

    /// How to start it in `mode` for the journal source `instance`, as the person
    /// approved it: in its own folder, with only the record kinds it declared.
    ///
    /// # Errors
    ///
    /// As [`Installed::check`]; [`Error::Refused`] when it does not support `mode`.
    pub fn launch(
        &self,
        mode: Mode,
        instance: &str,
        language: &str,
        time_zone: &str,
    ) -> Result<Launch> {
        let manifest = self.check()?;
        if !manifest.modes.contains(&mode) {
            return Err(Error::Refused(format!(
                "The connector {} does not {}.",
                manifest.id,
                if mode == Mode::Sync {
                    "sync on its own"
                } else {
                    "import files"
                }
            )));
        }
        let mut launch = Launch::new(
            command_in(&manifest.command, &self.folder),
            instance,
            language,
            time_zone,
        );
        launch.mode = mode;
        launch.kinds = Some(manifest.kinds.clone());
        launch.working_dir = Some(self.folder.clone());
        Ok(launch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"protocol = 1
id = "csv-events"
name = { en = "Events from a spreadsheet", fr = "Événements d'un tableur" }
summary = "Your events."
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

    fn installed(dir: &Path) -> Installed {
        std::fs::write(dir.join(MANIFEST_FILE), MANIFEST).unwrap();
        let (manifest, folder) = read_manifest(dir).unwrap();
        Installed {
            folder,
            installed: "2026-12-04T10:00:00+01:00".to_owned(),
            manifest,
        }
    }

    #[test]
    fn installed_connectors_are_kept_and_removed() {
        let vault = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let mut community = Community::load(vault.path()).unwrap();
        assert!(community.list().is_empty());
        community.add(installed(folder.path())).unwrap();
        let again = Community::load(vault.path()).unwrap();
        assert_eq!(again.list().len(), 1);
        assert_eq!(again.get("csv-events"), community.get("csv-events"));
        community.add(installed(folder.path())).unwrap();
        assert_eq!(
            Community::load(vault.path()).unwrap().list().len(),
            1,
            "replaced"
        );
        assert!(community.remove("csv-events").unwrap());
        assert!(!community.remove("csv-events").unwrap());
        assert!(Community::load(vault.path()).unwrap().list().is_empty());
    }

    #[test]
    fn a_changed_manifest_does_not_run() {
        let folder = tempfile::tempdir().unwrap();
        let connector = installed(folder.path());
        let launch = connector
            .launch(Mode::Import, "csv-events", "en", "Europe/Paris")
            .unwrap();
        assert_eq!(
            launch.working_dir.as_deref(),
            Some(connector.folder.as_path())
        );
        assert_eq!(launch.kinds, Some(vec!["calendar.event".to_owned()]));
        assert_eq!(connector.problem(), None);
        assert!(
            connector
                .launch(Mode::Sync, "csv-events-2", "en", "Europe/Paris")
                .is_err(),
            "a mode it does not declare"
        );

        // A host the person never saw.
        let more = MANIFEST.replace("network = []", "network = [\"api.example.org\"]");
        std::fs::write(folder.path().join(MANIFEST_FILE), more).unwrap();
        assert_eq!(connector.problem(), Some("changed"));
        let Err(Error::Refused(message)) = connector.check() else {
            panic!("a changed manifest runs");
        };
        assert!(message.contains("install it again"), "{message}");

        std::fs::remove_file(folder.path().join(MANIFEST_FILE)).unwrap();
        assert_eq!(connector.problem(), Some("missing"));
        let Err(Error::Refused(message)) = connector.check() else {
            panic!("a missing manifest runs");
        };
        assert!(message.contains("no longer"), "{message}");
    }

    #[test]
    fn a_program_beside_the_manifest() {
        let folder = Path::new("/connectors/csv");
        assert_eq!(
            command_in(&["./run".to_owned(), "x".to_owned()], folder),
            [
                folder.join("./run").to_string_lossy().into_owned(),
                "x".to_owned()
            ]
        );
        assert_eq!(command_in(&["python3".to_owned()], folder), ["python3"]);
    }
}
