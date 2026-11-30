//! Encrypting a sensitive category from the command line (decision 0021).

// Test helpers may panic: a failed expectation is a failed test.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::process::{Command, Output, Stdio};

const DOCTOR: &str = "---\nid: 01jcx8m2p4q6r8t0v2w4y6z801\ntype: person\ncategory: health\ncreated: 2026-11-01T09:00:00+01:00\nupdated: 2026-11-01T09:00:00+01:00\nname: Dr Martin\n---\n\n## Faits\n\n- Cardiologue. ^f-2bge\n";

fn ipse(secrets: &Path, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ipse"))
        .args(args)
        .env("IPSE_SECRETS_FILE", secrets)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

/// Runs `ipse category encrypt`, writing down the phrase it shows and giving back the
/// words it asks for. Returns the phrase.
fn encrypt(secrets: &Path, vault: &str, category: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ipse"))
        .args(["category", "encrypt", category, "--vault", vault])
        .env("IPSE_SECRETS_FILE", secrets)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut words = Vec::new();
    let mut said = String::new();
    let mut line = String::new();
    while stdout.read_line(&mut line).unwrap() > 0 {
        said.push_str(&line);
        let text = line.trim();
        if let Some((n, word)) = text.split_once(". ")
            && n.trim().parse::<usize>().is_ok()
        {
            words.push(word.to_owned());
        }
        if let Some(at) = text
            .strip_prefix("Word ")
            .and_then(|r| r.strip_suffix(" of your phrase:"))
        {
            let at: usize = at.parse().unwrap();
            writeln!(stdin, "{}", words[at - 1]).unwrap();
        }
        line.clear();
    }
    let status = child.wait().unwrap();
    assert!(status.success(), "{said}");
    assert!(said.contains("Health is encrypted: 1 file."), "{said}");
    assert!(said.contains("Ipse cannot recover a lost phrase"), "{said}");
    assert_eq!(words.len(), 24, "{said}");
    words.join(" ")
}

#[test]
fn a_category_is_encrypted_opened_elsewhere_copied_and_decrypted() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("memoire");
    let vault_arg = vault.to_str().unwrap();
    let secrets = dir.path().join("secrets.json");
    let init = ipse(
        &secrets,
        &[
            "init",
            vault_arg,
            "--name",
            "Camille Durand",
            "--language",
            "fr",
        ],
        "",
    );
    assert!(init.status.success(), "{init:?}");
    let doctor = vault.join("people/dr-martin.md");
    std::fs::write(&doctor, DOCTOR).unwrap();

    let phrase = encrypt(&secrets, vault_arg, "health");
    let on_disk = std::fs::read_to_string(&doctor).unwrap();
    assert!(on_disk.contains("encrypted: age") && !on_disk.contains("Martin"));
    let list = ipse(&secrets, &["category", "list", "--vault", vault_arg], "");
    let list = String::from_utf8_lossy(&list.stdout);
    assert!(
        list.contains("health (Health): sensitive, encrypted"),
        "{list}"
    );

    // This computer keeps the key: nothing to fix.
    let check = ipse(&secrets, &["check", "--vault", vault_arg], "");
    assert!(check.status.success(), "{check:?}");

    // Another computer: no key in its keychain.
    let elsewhere = dir.path().join("elsewhere.json");
    let check = ipse(&elsewhere, &["check", "--vault", vault_arg], "");
    let said = String::from_utf8_lossy(&check.stdout);
    assert!(said.contains("recovery phrase"), "{said}");
    let wrong = ipse(
        &elsewhere,
        &["category", "unlock", "--vault", vault_arg],
        &format!("{} art\n", ["abandon"; 23].join(" ")),
    );
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("not the one of this memory"));
    let unlock = ipse(
        &elsewhere,
        &["category", "unlock", "--vault", vault_arg],
        &format!("{phrase}\n"),
    );
    assert!(unlock.status.success(), "{unlock:?}");
    let check = ipse(&elsewhere, &["check", "--vault", vault_arg], "");
    assert!(check.status.success(), "{check:?}");

    // Leaving Ipse: a copy in clear.
    let copy = dir.path().join("copie");
    let out = ipse(
        &elsewhere,
        &[
            "decrypt",
            "--all",
            "--to",
            copy.to_str().unwrap(),
            "--vault",
            vault_arg,
        ],
        "",
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        std::fs::read_to_string(copy.join("people/dr-martin.md")).unwrap(),
        DOCTOR
    );
    assert!(!copy.join(".git").exists());

    // And back in clear in the memory itself.
    let out = ipse(
        &secrets,
        &["category", "decrypt", "health", "--vault", vault_arg],
        "",
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(std::fs::read_to_string(&doctor).unwrap(), DOCTOR);
}

#[test]
fn a_wrong_word_encrypts_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("memoire");
    let vault_arg = vault.to_str().unwrap();
    let secrets = dir.path().join("secrets.json");
    ipse(
        &secrets,
        &[
            "init",
            vault_arg,
            "--name",
            "Camille Durand",
            "--language",
            "fr",
        ],
        "",
    );
    std::fs::write(vault.join("people/dr-martin.md"), DOCTOR).unwrap();
    let out = ipse(
        &secrets,
        &["category", "encrypt", "health", "--vault", vault_arg],
        "notaword\nnotaword\nnotaword\n",
    );
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("nothing was encrypted"));
    assert_eq!(
        std::fs::read_to_string(vault.join("people/dr-martin.md")).unwrap(),
        DOCTOR
    );
}
