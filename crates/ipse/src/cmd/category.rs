//! `ipse category` and `ipse decrypt --all`: encrypting the sensitive categories the
//! person chose (decision 0021).

use std::io::{BufRead as _, Write as _};
use std::path::{Path, PathBuf};

use ipse_core::connector::Instances;
use ipse_core::rights::{Categories, category_label};
use ipse_core::seal::{self, Key, PHRASE_WORDS};
use ipse_core::vault::{Language, Vault};
use ipse_core::{Error, Result};

use crate::keychain::keep_key;

/// Which journal sources write only into the categories of `encrypted`: those whose
/// records are encrypted with them. Each source is a folder of `journal/`; its
/// categories are those of its connector (Home Assistant adds `location` when it reads
/// the phone's positions).
pub(crate) fn journals_for(root: &Path) -> impl Fn(&[String]) -> Vec<String> + use<> {
    let instances = Instances::load(root).ok();
    let mut sources: Vec<(String, Vec<String>)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root.join("journal")) {
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let source = entry.file_name().to_string_lossy().into_owned();
            let instance = instances.as_ref().and_then(|i| i.get(&source)).cloned();
            let connector = instance
                .as_ref()
                .map_or_else(|| connector_of(&source).to_owned(), |i| i.connector.clone());
            let mut categories = match connector.as_str() {
                c if c == crate::connectors::timeline::ID => vec!["location".to_owned()],
                c if c == crate::connectors::homeassistant::ID => vec!["home".to_owned()],
                c => manifest_category(c).into_iter().collect(),
            };
            if instance
                .as_ref()
                .is_some_and(super::server::reads_positions)
            {
                categories.push("location".to_owned());
            }
            if !categories.is_empty() {
                sources.push((source, categories));
            }
        }
    }
    sources.sort();
    move |encrypted: &[String]| {
        sources
            .iter()
            .filter(|(_, categories)| categories.iter().all(|c| encrypted.contains(c)))
            .map(|(source, _)| source.clone())
            .collect()
    }
}

/// `calendar-2` is an instance of `calendar`.
fn connector_of(source: &str) -> &str {
    match source.rsplit_once('-') {
        Some((connector, n)) if n.bytes().all(|b| b.is_ascii_digit()) => connector,
        _ => source,
    }
}

/// The category a built-in connector writes into.
fn manifest_category(connector: &str) -> Option<String> {
    use crate::connectors::{calendar, cloud, contacts, dav, immich, jellyfin};
    let manifest = match connector {
        c if cloud::provider(c).is_some() => cloud::manifest(cloud::provider(c)?),
        c if c == calendar::ID => calendar::manifest(),
        c if c == contacts::ID => contacts::manifest(),
        c if c == dav::ID => dav::manifest(),
        c if c == immich::ID => immich::manifest(),
        c if c == jellyfin::ID => jellyfin::manifest(),
        _ => return None,
    };
    Some(manifest.category)
}

fn open(vault: Option<PathBuf>) -> Result<Vault> {
    Vault::open(&vault.unwrap_or_else(|| PathBuf::from(".")))
}

/// `ipse category list`.
pub(crate) fn list(vault: Option<PathBuf>) -> Result<()> {
    let vault = open(vault)?;
    let settings = vault.settings();
    let categories = Categories::of(settings);
    let sensitive = categories.sensitive();
    for name in categories.all() {
        let label = settings
            .categories()
            .get(name)
            .and_then(|c| c.label.clone())
            .unwrap_or_else(|| category_label(name, Language::En));
        let mut notes = Vec::new();
        if sensitive.contains(&name) {
            notes.push("sensitive");
        }
        if settings.encrypted().iter().any(|c| c == name) {
            notes.push("encrypted");
        }
        if notes.is_empty() {
            println!("{name} ({label})");
        } else {
            println!("{name} ({label}): {}", notes.join(", "));
        }
    }
    Ok(())
}

/// `ipse category encrypt <name>`.
pub(crate) fn encrypt(name: &str, vault: Option<PathBuf>) -> Result<()> {
    let mut vault = open(vault)?;
    let root = vault.root().to_owned();
    let key = if vault.settings().recipient().is_none() {
        new_key()?
    } else if let Some(key) = seal::key(&root) {
        key
    } else {
        println!("This memory is already encrypted with a key this computer does not have.");
        ask_phrase(&vault)?
    };
    keep_key(&key)?;
    let switched = seal::encrypt(&mut vault, name, &key, &journals_for(&root))?;
    let label = category_label(name, Language::En);
    println!(
        "{label} is encrypted: {}. Files that come into it are encrypted when written.",
        files(switched.files.len())
    );
    if !switched.sources.is_empty() {
        println!(
            "The journal of {} is encrypted with it.",
            switched.sources.join(", ")
        );
    }
    println!("File names are not hidden: give a neutral name to a file whose name says too much.");
    println!(
        "Earlier versions in the history stay in clear. AIs allowed to read {label} still read it, and online AIs send what they read to their maker."
    );
    Ok(())
}

/// `ipse category decrypt <name>`.
pub(crate) fn decrypt(name: &str, vault: Option<PathBuf>) -> Result<()> {
    let mut vault = open(vault)?;
    let root = vault.root().to_owned();
    if vault.settings().recipient().is_some() && seal::key(&root).is_none() {
        let key = ask_phrase(&vault)?;
        keep_key(&key)?;
        seal::unlock(&root, key);
    }
    let switched = seal::decrypt(&mut vault, name, &journals_for(&root))?;
    println!(
        "{} is in clear again: {}.",
        category_label(name, Language::En),
        files(switched.files.len())
    );
    Ok(())
}

/// `ipse category forget-history <name>`, once the person typed `forget`.
pub(crate) fn forget(name: &str, vault: Option<PathBuf>) -> Result<()> {
    let vault = open(vault)?;
    let label = category_label(name, Language::En);
    println!(
        "This rewrites the history of this memory without the versions in clear of the files of {label}. It cannot be undone. Type forget to go on:"
    );
    if read_line()? != "forget" {
        println!("Nothing was changed.");
        return Ok(());
    }
    let forgotten = seal::forget_history(&vault, name)?;
    println!(
        "{} in clear of {label} forgotten.",
        if forgotten.versions == 1 {
            "1 earlier version".to_owned()
        } else {
            format!("{} earlier versions", forgotten.versions)
        }
    );
    if forgotten.packed {
        println!(
            "Git had packed this history: run `git gc --prune=now` in the memory's folder to delete them from its packs too."
        );
    }
    Ok(())
}

/// `ipse category unlock`.
pub(crate) fn unlock(vault: Option<PathBuf>) -> Result<()> {
    let vault = open(vault)?;
    if vault.settings().recipient().is_none() {
        println!("Nothing in this memory is encrypted.");
        return Ok(());
    }
    let key = ask_phrase(&vault)?;
    keep_key(&key)?;
    seal::unlock(vault.root(), key);
    println!("The encrypted files open on this computer now; the key is in its keychain.");
    Ok(())
}

/// `ipse decrypt --all --to <folder>`.
pub(crate) fn decrypt_all(all: bool, to: &Path, vault: Option<PathBuf>) -> Result<()> {
    if !all {
        return Err(Error::Refused(
            "Say --all: the copy has every encrypted category in clear.".to_owned(),
        ));
    }
    let vault = open(vault)?;
    let key = match seal::key(vault.root()) {
        Some(key) => key,
        None if vault.settings().recipient().is_some() => ask_phrase(&vault)?,
        None => Key::generate(),
    };
    let copied = seal::decrypted_copy(vault.root(), to, &key)?;
    println!(
        "Copied {} to {}, {} of them decrypted. The history is not copied.",
        files(copied.files),
        to.display(),
        copied.decrypted.len()
    );
    Ok(())
}

fn files(n: usize) -> String {
    if n == 1 {
        "1 file".to_owned()
    } else {
        format!("{n} files")
    }
}

/// A new key, once the person wrote its phrase down and gave three of its words back.
fn new_key() -> Result<Key> {
    let key = Key::generate();
    println!("Your recovery phrase. Write it down and keep it somewhere safe:");
    println!();
    for (i, word) in key.phrase().iter().enumerate() {
        println!("{:>2}. {word}", i + 1);
    }
    println!();
    println!(
        "It is the only way to open the encrypted files on another computer, from a backup, or if this computer's keychain is lost. Ipse cannot recover a lost phrase, and will not show it again."
    );
    let mut given = Vec::with_capacity(3);
    for at in Key::positions_to_ask() {
        println!("Word {at} of your phrase:");
        given.push((at, read_line()?));
    }
    let given: Vec<(usize, &str)> = given.iter().map(|(at, w)| (*at, w.as_str())).collect();
    if !key.has_words(&given) {
        return Err(Error::Refused(
            "These words are not those of the phrase: nothing was encrypted. Run the command again for a new phrase."
                .to_owned(),
        ));
    }
    Ok(key)
}

/// The memory's key, from its recovery phrase typed by the person.
fn ask_phrase(vault: &Vault) -> Result<Key> {
    println!("Type your recovery phrase ({PHRASE_WORDS} words):");
    let key = Key::from_phrase(&read_line()?)?;
    if vault.settings().recipient() != Some(key.recipient().as_str()) {
        return Err(Error::Refused(
            "This recovery phrase is not the one of this memory.".to_owned(),
        ));
    }
    Ok(key)
}

fn read_line() -> Result<String> {
    let io = |source| Error::Io {
        action: "read",
        path: PathBuf::from("<keyboard>"),
        source,
    };
    std::io::stdout().flush().map_err(io)?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).map_err(io)?;
    Ok(line.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instances_count_as_their_connector() {
        assert_eq!(connector_of("calendar-2"), "calendar");
        assert_eq!(connector_of("timeline"), "timeline");
        assert_eq!(connector_of("my-thing"), "my-thing");
    }

    #[test]
    fn only_sources_that_write_into_encrypted_categories_alone() {
        let dir = tempfile::tempdir().unwrap();
        for source in ["google-timeline", "calendar-2", "homeassistant"] {
            std::fs::create_dir_all(dir.path().join("journal").join(source)).unwrap();
        }
        let journals = journals_for(dir.path());
        assert_eq!(journals(&["location".to_owned()]), ["google-timeline"]);
        assert_eq!(
            journals(&["home".to_owned(), "location".to_owned()]),
            ["google-timeline", "homeassistant"]
        );
        assert!(journals(&["health".to_owned()]).is_empty());
    }
}
