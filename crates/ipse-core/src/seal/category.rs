//! Turning encryption on and off for one category, each as one change of the history
//! (decision 0021, "History").

use std::path::PathBuf;

use super::{Key, unlock};
use crate::rights::{Categories, category_label};
use crate::vault::{MemoryFile, SETTINGS_FILE, Settings, Source, Vault, memory_files};
use crate::{Error, Result};

/// What turning encryption on or off for a category did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switched {
    /// The category.
    pub category: String,
    /// Its files written again, encrypted or in clear, relative to the vault.
    pub files: Vec<PathBuf>,
    /// The journal's sources encrypted or decrypted with it.
    pub sources: Vec<String>,
}

/// Encrypts every file of `category` with `key`, and every file that comes into it
/// from now on, as one change of the history by the person, named "Encrypt
/// <category>". The key is given to the core for this vault ([`unlock`]); the first
/// category encrypted sets the memory's key, kept in the settings by its public half.
/// `journals` says, for a list of encrypted categories, which journal sources write
/// only into them: their records are encrypted too.
///
/// # Errors
///
/// [`Error::Refused`] when the category is not sensitive, is already encrypted, or the
/// memory is already encrypted with another key; [`Error::Locked`] or
/// [`Error::Invalid`] when a file of the category cannot be read: nothing is
/// recorded then, and the files already written are written back in clear.
pub fn encrypt(
    vault: &mut Vault,
    category: &str,
    key: &Key,
    journals: &dyn Fn(&[String]) -> Vec<String>,
) -> Result<Switched> {
    let settings = vault.settings().clone();
    if !Categories::of(&settings).sensitive().contains(&category) {
        return Err(Error::Refused(format!(
            "Only a sensitive category can be encrypted, and `{category}` is not one. Declare it sensitive first."
        )));
    }
    if settings.encrypted().iter().any(|c| c == category) {
        return Err(Error::Refused(format!(
            "The category `{category}` is already encrypted."
        )));
    }
    let recipient = key.recipient();
    if settings.recipient().is_some_and(|r| r != recipient) {
        return Err(Error::Refused(
            "This memory is already encrypted with another key: give its recovery phrase."
                .to_owned(),
        ));
    }
    let mut list = settings.encrypted().to_vec();
    list.push(category.to_owned());
    unlock(vault.root(), key.clone());
    let label = category_label(category, crate::vault::Language::En);
    let sources = journals(&list);
    switch(
        vault,
        category,
        &recipient,
        (&list, &sources),
        &format!("Encrypt {label}"),
    )
}

/// Writes every file of `category` in clear again, as one change of the history by the
/// person, named "Decrypt <category>". The vault's key must have been given
/// ([`unlock`]). `journals` is as for [`encrypt`].
///
/// # Errors
///
/// [`Error::Refused`] when the category is not encrypted; [`Error::Locked`] when the
/// key was not given; [`Error::Invalid`] when a file does not decrypt.
pub fn decrypt(
    vault: &mut Vault,
    category: &str,
    journals: &dyn Fn(&[String]) -> Vec<String>,
) -> Result<Switched> {
    let settings = vault.settings().clone();
    if !settings.encrypted().iter().any(|c| c == category) {
        return Err(Error::Refused(format!(
            "The category `{category}` is not encrypted."
        )));
    }
    let Some(recipient) = settings.recipient().map(str::to_owned) else {
        return Err(Error::Refused(format!(
            "The category `{category}` is not encrypted."
        )));
    };
    if super::key(vault.root()).is_none() {
        return Err(Error::Locked {
            path: vault.root().join(SETTINGS_FILE),
        });
    }
    let list: Vec<String> = settings
        .encrypted()
        .iter()
        .filter(|c| *c != category)
        .cloned()
        .collect();
    let label = category_label(category, crate::vault::Language::En);
    let sources = journals(&list);
    switch(
        vault,
        category,
        &recipient,
        (&list, &sources),
        &format!("Decrypt {label}"),
    )
}

/// Sets the encrypted categories to `list` and the encrypted journals to `sources`,
/// writes again every file of `category`, and
/// records it all as one change named `summary`.
fn switch(
    vault: &mut Vault,
    category: &str,
    recipient: &str,
    (list, sources): (&[String], &[String]),
    summary: &str,
) -> Result<Switched> {
    let root = vault.root().to_owned();
    let history = vault.history()?;
    let mut change = history.change(Source::Person)?;

    // Every file of the category, read before the settings change: an encrypted one
    // must open with the key now, or nothing is changed.
    let mut files = Vec::new();
    for path in memory_files(&root)? {
        match MemoryFile::read(&path) {
            Ok(file) if file.common().category.as_str() == category => files.push(file),
            Ok(_) => {}
            Err(Error::Invalid { .. }) => {
                // Either not a memory file Ipse reads (left alone, as `ipse check`
                // says), or an encrypted file of this category that does not open.
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                if super::Stub::find(&text).is_some_and(|s| s.category == category) {
                    return Err(Error::Invalid {
                        path: path.clone(),
                        line: None,
                        problem: "this encrypted file does not open with the key of this memory: nothing was changed".to_owned(),
                    });
                }
            }
            Err(e) => return Err(e),
        }
    }

    let settings_path = root.join(SETTINGS_FILE);
    let before = std::fs::read(&settings_path).map_err(|source| Error::Io {
        action: "read",
        path: settings_path.clone(),
        source,
    })?;
    let settings = Settings::set_encrypted(&settings_path, recipient, list, sources)?;
    change.touched(&settings_path);

    let mut written = Vec::with_capacity(files.len());
    let mut failed = None;
    for file in &files {
        match file.write_unsynced() {
            Ok(_) => {
                written.push(file.path().to_owned());
                change.touched(file.path());
            }
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
    }
    if let Some(error) = failed {
        // Back as before: the settings first, then the files already written.
        crate::vault::write_atomic(&settings_path, &before)?;
        super::forget_settings();
        for file in &files {
            if written.iter().any(|w| w == file.path()) {
                file.write_unsynced()?;
            }
        }
        return Err(error);
    }
    crate::vault::sync_files(&written)?;
    let sources = super::journal::switch(&root, &settings)?;
    change.commit(summary)?;
    vault.reload_settings(settings);
    let files = written
        .into_iter()
        .map(|p| p.strip_prefix(&root).map(PathBuf::from).unwrap_or(p))
        .collect();
    Ok(Switched {
        category: category.to_owned(),
        files,
        sources,
    })
}

/// What forgetting a category's earlier versions did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Forgotten {
    /// Versions in clear rewritten out of the history.
    pub versions: usize,
    /// Git had packed the history: `git gc --prune=now` deletes them from its packs.
    pub packed: bool,
}

/// Rewrites out of the history every version in clear of the files of `category`, an
/// encrypted category: what git kept from before it was encrypted. The changes keep
/// their dates and summaries. This cannot be undone, and is never done on its own:
/// the person asks for it (decision 0021).
///
/// # Errors
///
/// [`Error::Refused`] when the category is not encrypted; [`Error::Io`] when the
/// vault's folders cannot be read; [`Error::History`] when the history cannot be
/// rewritten.
pub fn forget_history(vault: &Vault, category: &str) -> Result<Forgotten> {
    if !vault.settings().encrypted().iter().any(|c| c == category) {
        return Err(Error::Refused(format!(
            "The category `{category}` is not encrypted: encrypt it before forgetting its earlier versions."
        )));
    }
    let root = vault.root();
    let mut paths = std::collections::BTreeSet::new();
    for path in memory_files(root)? {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        if super::Stub::find(&text).is_some_and(|s| s.category == category)
            && let Ok(relative) = path.strip_prefix(root)
        {
            paths.insert(relative.to_string_lossy().replace('\\', "/"));
        }
    }
    let history = vault.history()?;
    let (versions, packed) = history.forget(&paths, |bytes| {
        std::str::from_utf8(bytes).is_ok_and(super::is_sealed)
    })?;
    Ok(Forgotten { versions, packed })
}
