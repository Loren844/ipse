//! `ipse check-connector`, the conformance test of the connector kit (issue #330): the
//! Python template passes it, and broken connectors fail it with a clear message.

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

/// A copy of the template in a new folder, started with `python`, with `connector.py`
/// replaced by `script` when given.
fn connector(python: &str, script: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in ["ipse_connector.py", "connector.py", "connector.toml"] {
        std::fs::copy(template().join(name), dir.path().join(name)).unwrap();
    }
    let manifest = std::fs::read_to_string(dir.path().join("connector.toml"))
        .unwrap()
        .replace("[\"python3\",", &format!("[{python:?},"));
    std::fs::write(dir.path().join("connector.toml"), manifest).unwrap();
    if let Some(script) = script {
        std::fs::write(dir.path().join("connector.py"), script).unwrap();
    }
    dir
}

fn check(dir: &Path, extra: &[&str]) -> (Output, String) {
    let sample = template().join("sample/events.csv");
    let out = Command::new(env!("CARGO_BIN_EXE_ipse"))
        .arg("check-connector")
        .arg(dir.join("connector.toml"))
        .arg("--file")
        .arg(sample)
        .args(extra)
        .output()
        .expect("the ipse binary runs");
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out, text)
}

#[test]
fn the_template_follows_the_protocol() {
    let Some(python) = python() else {
        eprintln!("No Python 3 here: the template is not checked.");
        return;
    };
    let dir = connector(&python, None);
    let kept = dir.path().join("memory");
    let (out, text) = check(dir.path(), &["--keep", kept.to_str().unwrap()]);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("calendar.event: 4"), "{text}");
    assert!(text.contains("events/ 4"), "{text}");
    assert!(
        text.contains("Second run, on the same files: done, 0 written"),
        "{text}"
    );
    assert!(
        text.contains("The connector follows the protocol."),
        "{text}"
    );
    // The memory it made is a memory Ipse opens.
    let events = std::fs::read_dir(kept.join("events")).unwrap().count();
    assert!(events > 0);
}

#[test]
fn something_that_is_not_json_fails_the_check() {
    let Some(python) = python() else { return };
    let dir = connector(&python, Some("print('hello there', flush=True)\n"));
    let (out, text) = check(dir.path(), &[]);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("not a protocol message"), "{text}");
}

#[test]
fn a_kind_the_manifest_does_not_declare_is_rejected() {
    let Some(python) = python() else { return };
    let script = r#"
from ipse_connector import Session

def read(session):
    session.send({"kind": "music.played", "op": "observe", "observed_at": "2026-11-14T20:00:00Z", "data": {"track": "A song"}})
    return {}

Session.run(read, connector="csv-events", version="0.1.0")
"#;
    let dir = connector(&python, Some(script));
    let (out, text) = check(dir.path(), &[]);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("1 records were rejected"), "{text}");
}

#[test]
fn a_connector_that_fails_fails_the_check() {
    let Some(python) = python() else { return };
    let script = r#"
from ipse_connector import Session

def read(session):
    raise KeyError("a bug")

Session.run(read, connector="csv-events", version="0.1.0")
"#;
    let dir = connector(&python, Some(script));
    let (out, text) = check(dir.path(), &[]);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("instead of done"), "{text}");
    assert!(text.contains("internal error: KeyError"), "{text}");
    assert!(!text.contains("follows the protocol"), "{text}");
}

#[test]
fn ids_that_change_on_each_run_fail_the_check() {
    let Some(python) = python() else { return };
    let script = r#"
import uuid
from ipse_connector import Session

def read(session):
    session.send({"kind": "calendar.event", "op": "upsert", "external_id": str(uuid.uuid4()), "observed_at": "2026-11-14T19:00:00Z", "data": {"title": "Dinner", "start": "2026-11-14T20:00:00+01:00"}})
    return {}

Session.run(read, connector="csv-events", version="0.1.0")
"#;
    let dir = connector(&python, Some(script));
    let (out, text) = check(dir.path(), &[]);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("came in again"), "{text}");
}

#[test]
fn a_bad_manifest_is_explained_before_anything_runs() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        template().join("connector.toml"),
        dir.path().join("connector.toml"),
    )
    .unwrap();
    let manifest = std::fs::read_to_string(dir.path().join("connector.toml"))
        .unwrap()
        .replace("id = \"csv-events\"", "id = \"contacts\"");
    std::fs::write(dir.path().join("connector.toml"), manifest).unwrap();
    let (out, text) = check(dir.path(), &[]);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("built into Ipse"), "{text}");
    assert!(text.contains("Fix the manifest first"), "{text}");
}
