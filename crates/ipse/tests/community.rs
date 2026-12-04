//! Community connectors (issue #331), from the command line: the kit's template is
//! installed and imports its sample, a connector that syncs runs on its own with its
//! secret from the keychain, a changed manifest stops it, and removing it leaves the
//! memory as it is. Data invented.

// Test helpers may panic: a failed expectation is a failed test.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The template, from the repository's root.
fn template() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kit/connector-template-python")
}

/// A Python 3 on this computer, or `None` to skip: the kit's template is in Python.
fn python() -> Option<String> {
    ["python3", "python"].into_iter().find_map(|name| {
        let out = Command::new(name).arg("--version").output().ok()?;
        let version = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        (out.status.success() && version.contains("Python 3")).then(|| name.to_owned())
    })
}

/// A copy of the template in `dir`, started with `python`, its manifest changed by
/// `edit` and `connector.py` replaced by `script` when given.
fn connector(dir: &Path, python: &str, edit: impl Fn(String) -> String, script: Option<&str>) {
    std::fs::create_dir_all(dir.join("sample")).unwrap();
    for name in [
        "ipse_connector.py",
        "connector.py",
        "connector.toml",
        "sample/events.csv",
    ] {
        std::fs::copy(template().join(name), dir.join(name)).unwrap();
    }
    // A Windows checkout has CRLF line endings: the edits match LF ones.
    let manifest = std::fs::read_to_string(dir.join("connector.toml"))
        .unwrap()
        .replace("\r\n", "\n")
        .replace("[\"python3\",", &format!("[{python:?},"));
    std::fs::write(dir.join("connector.toml"), edit(manifest)).unwrap();
    if let Some(script) = script {
        std::fs::write(dir.join("connector.py"), script).unwrap();
    }
}

struct Memory {
    _dir: tempfile::TempDir,
    root: PathBuf,
    secrets: PathBuf,
}

fn memory() -> Memory {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("memory");
    let secrets = dir.path().join("secrets.json");
    let memory = Memory {
        _dir: dir,
        root,
        secrets,
    };
    let out = memory.ipse(&[
        "init",
        "--name",
        "Alex Martin",
        "--language",
        "fr",
        "--time-zone",
        "Europe/Paris",
    ]);
    assert!(out.status.success(), "{}", text(&out));
    memory
}

impl Memory {
    /// Runs `ipse` in the memory's folder, with no terminal and the test keychain.
    fn ipse(&self, args: &[&str]) -> Output {
        self.ipse_with(args, &[])
    }

    fn ipse_with(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        std::fs::create_dir_all(&self.root).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_ipse"));
        command
            .args(args)
            .current_dir(&self.root)
            .env("IPSE_TEST_SECRETS", &self.secrets)
            .stdin(std::process::Stdio::null());
        for (name, value) in env {
            command.env(name, value);
        }
        command.output().unwrap()
    }

    fn events(&self) -> usize {
        walk(&self.root.join("events"))
    }
}

fn walk(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            let path = e.path();
            if path.is_dir() {
                walk(&path)
            } else {
                usize::from(path.extension().is_some_and(|x| x == "md"))
            }
        })
        .sum()
}

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

#[test]
fn the_template_installs_imports_its_sample_and_is_removed() {
    let Some(python) = python() else { return };
    let memory = memory();
    let folder = memory.root.parent().unwrap().join("csv-events");
    connector(&folder, &python, |m| m, None);
    let folder_arg = folder.to_str().unwrap();

    // Without a terminal and without --yes, the question is answered no.
    let out = memory.ipse(&["connector", "add", folder_arg]);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    for line in [
        "a community connector: written by someone else, not reviewed by Ipse",
        "Network: none.",
        "Files: only those you give it.",
        "Secrets: none.",
        "calendar.event, in the category agenda",
        "Not installed.",
    ] {
        assert!(said.contains(line), "{line} in {said}");
    }
    assert!(text(&memory.ipse(&["connector", "list"])).contains("No community connector"));

    let out = memory.ipse(&["connector", "add", folder_arg, "--yes"]);
    assert!(out.status.success(), "{}", text(&out));
    let list = text(&memory.ipse(&["connector", "list"]));
    assert!(list.contains("csv-events 0.1.0"), "{list}");
    assert!(list.contains("community"), "{list}");

    let sample = folder.join("sample/events.csv");
    let out = memory.ipse(&[
        "import",
        sample.to_str().unwrap(),
        "--connector",
        "csv-events",
    ]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("4 events added"), "{}", text(&out));
    assert_eq!(memory.events(), 4);
    let log = Command::new("git")
        .args(["log", "--format=%s", "-1"])
        .current_dir(&memory.root)
        .output();
    if let Ok(log) = log {
        let subject = String::from_utf8_lossy(&log.stdout);
        assert!(
            subject.is_empty() || subject.contains("community connector"),
            "{subject}"
        );
    }

    // A host the person did not see: it no longer runs.
    let manifest = folder.join("connector.toml");
    let text_before = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        text_before.replace("network = []", "network = [\"api.example.org\"]"),
    )
    .unwrap();
    let out = memory.ipse(&[
        "import",
        sample.to_str().unwrap(),
        "--connector",
        "csv-events",
    ]);
    assert!(!out.status.success());
    assert!(text(&out).contains("install it again"), "{}", text(&out));
    assert!(text(&memory.ipse(&["connector", "list"])).contains("changed since you installed it"));
    std::fs::write(&manifest, text_before).unwrap();

    let out = memory.ipse(&["connector", "remove", "csv-events"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("stays in your memory"));
    assert_eq!(memory.events(), 4, "what it brought stays");
    let out = memory.ipse(&[
        "import",
        sample.to_str().unwrap(),
        "--connector",
        "csv-events",
    ]);
    assert!(!out.status.success());
    assert!(
        !memory
            .ipse(&["connector", "remove", "csv-events"])
            .status
            .success()
    );
}

#[test]
fn a_manifest_to_fix_is_not_installed() {
    let Some(python) = python() else { return };
    let memory = memory();
    let folder = memory.root.parent().unwrap().join("calendar");
    connector(
        &folder,
        &python,
        |m| m.replace("id = \"csv-events\"", "id = \"calendar\""),
        None,
    );
    let out = memory.ipse(&["connector", "add", folder.to_str().unwrap(), "--yes"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("built into Ipse"), "{}", text(&out));
    let out = memory.ipse(&["connector", "add", memory.root.to_str().unwrap(), "--yes"]);
    assert!(!out.status.success());
    assert!(
        text(&out).contains("has no connector.toml"),
        "{}",
        text(&out)
    );
}

/// A connector that syncs: one event, whose title says whether its secret came.
const SYNC_SCRIPT: &str = r#"
from ipse_connector import Session

def read(session):
    title = "Secret reçu" if session.secrets.get("token") == "jeton-de-test" else "Sans secret"
    session.send({
        "kind": "calendar.event",
        "op": "upsert",
        "external_id": "sync-1",
        "observed_at": "2026-11-14T10:00:00+01:00",
        "data": {"title": title, "start": "2026-11-14"},
    })
    return {"complete": True}

Session.run(read, "sync-events", "0.2.0")
"#;

#[test]
fn a_connector_that_syncs_runs_on_its_own_with_its_secret() {
    let Some(python) = python() else { return };
    let memory = memory();
    let folder = memory.root.parent().unwrap().join("sync-events");
    connector(
        &folder,
        &python,
        |m| {
            m.replace("id = \"csv-events\"", "id = \"sync-events\"")
                .replace("version = \"0.1.0\"", "version = \"0.2.0\"")
                .replace("modes = [\"import\"]", "modes = [\"sync\"]")
                .replace("files = \"picked\"", "files = \"none\"")
                .replace("secrets = []", "secrets = [\"token\"]")
                .replace(
                    "# [sync]\n# default_every = \"1h\"",
                    "[sync]\ndefault_every = \"2h\"",
                )
        },
        Some(SYNC_SCRIPT),
    );
    let folder_arg = folder.to_str().unwrap();
    // No secret given: not installed.
    let out = memory.ipse(&["connector", "add", folder_arg, "--yes"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("IPSE_SECRET_TOKEN"), "{}", text(&out));

    let out = memory.ipse_with(
        &["connector", "add", folder_arg, "--yes"],
        &[("IPSE_SECRET_TOKEN", "jeton-de-test")],
    );
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("sync-events-2"), "{}", text(&out));
    let sources = std::fs::read_to_string(memory.root.join(".ipse/connectors.toml")).unwrap();
    assert!(sources.contains("sync-events-2"), "{sources}");
    assert!(sources.contains("2h"), "{sources}");
    let keychain = std::fs::read_to_string(&memory.secrets).unwrap();
    assert!(keychain.contains("sync-events-2/token"), "{keychain}");
    assert!(
        !sources.contains("jeton-de-test"),
        "the secret stays in the keychain"
    );

    let out = memory.ipse(&["sync"]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(memory.events(), 1, "{}", text(&out));
    let event = std::fs::read_dir(memory.root.join("events/2026"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(
        std::fs::read_to_string(event)
            .unwrap()
            .contains("Secret reçu"),
        "the secret it was approved for"
    );

    let out = memory.ipse(&["connector", "remove", "sync-events"]);
    assert!(out.status.success(), "{}", text(&out));
    let sources =
        std::fs::read_to_string(memory.root.join(".ipse/connectors.toml")).unwrap_or_default();
    assert!(!sources.contains("sync-events-2"), "{sources}");
    let keychain = std::fs::read_to_string(&memory.secrets).unwrap();
    assert!(!keychain.contains("sync-events-2/token"), "{keychain}");
    assert_eq!(memory.events(), 1, "what it brought stays");
}
