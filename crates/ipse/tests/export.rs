//! `ipse export` (issue #267): the demo memory exported, unzipped and opened again holds
//! the same files and the same history, without what Ipse rebuilds.

// Test helpers may panic: a failed expectation is a failed test.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;
use std::process::Command;

use ipse_core::rights::Gateway;
use ipse_core::vault::History;

const IPSE: &str = env!("CARGO_BIN_EXE_ipse");

/// Every file under `root`, by its path with `/`, with its bytes.
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let name = path
                    .strip_prefix(root)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_str().unwrap())
                    .collect::<Vec<_>>()
                    .join("/");
                found.insert(name, std::fs::read(&path).unwrap());
            }
        }
    }
    found
}

#[test]
fn the_demo_memory_exported_opens_again_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let memory = dir.path().join("Ipse demo");
    let out = Command::new(IPSE)
        .args([
            "init",
            memory.to_str().unwrap(),
            "--demo",
            "--language",
            "fr",
        ])
        .args(["--time-zone", "Europe/Paris"])
        .output()
        .unwrap();
    assert!(out.status.success());
    // Opened once, so that the search index exists.
    drop(Gateway::open(&memory).unwrap());
    assert!(memory.join(".ipse/index").is_dir());

    let zip = dir.path().join("backup.zip");
    let out = Command::new(IPSE)
        .args(["export", zip.to_str().unwrap(), "--vault"])
        .arg(&memory)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.contains("backup.zip"), "{said}");
    assert!(said.contains(" MB)") || said.contains(" kB)"), "{said}");
    assert!(
        said.contains("docs/guide/install.md#back-up-your-memory"),
        "{said}"
    );

    let copy = dir.path().join("unzipped");
    zip::ZipArchive::new(File::open(&zip).unwrap())
        .unwrap()
        .extract(&copy)
        .unwrap();

    // The same files, but the index and the lock.
    let mut expected = files(&memory);
    expected.retain(|name, _| !name.starts_with(".ipse/index/") && name != ".ipse/write.lock");
    let found = files(&copy);
    assert_eq!(
        found.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>()
    );
    assert!(found == expected, "a file differs");

    // It opens as a memory, with its history.
    let before = History::open(&memory).unwrap().entries(1000).unwrap();
    let after = History::open(&copy).unwrap().entries(1000).unwrap();
    assert!(!after.is_empty());
    assert_eq!(after.len(), before.len());
    let mut gateway = Gateway::open(&copy).unwrap();
    assert!(gateway.fresh_owner().unwrap().about_me().is_some());

    // Exported again, the file is replaced.
    let out = Command::new(IPSE)
        .args(["export", zip.to_str().unwrap(), "--vault"])
        .arg(&memory)
        .output()
        .unwrap();
    assert!(out.status.success());
    // Never inside the memory.
    let out = Command::new(IPSE)
        .args(["export", "inside.zip", "--vault"])
        .arg(&memory)
        .current_dir(&memory)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!memory.join("inside.zip").exists());
}
