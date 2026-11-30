//! Encrypting the categories the person chose (decision 0021).
//!
//! - A memory has one [`Key`], kept in the system keychain by the program that opens
//!   the memory, and given to the core with [`unlock`]. Its recovery phrase is the key
//!   itself in 24 words.
//! - Which categories are encrypted, and to which public key, is in the vault's
//!   settings (`encrypted`, `recipient`). Every write of a memory file reads them (see
//!   [`MemoryFile::write`](crate::vault::MemoryFile::write)), so a change made by
//!   another program is seen at once; they are cached by the settings file's size and
//!   date.
//! - Reading a file that is encrypted decrypts it in memory, with the key [`unlock`]
//!   gave for its vault; without it, the read fails with [`Error::Locked`]. Nothing
//!   decrypted is ever written to disk.

mod category;
pub(crate) mod journal;
mod key;
mod stub;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::SystemTime;

pub use category::{Switched, decrypt, encrypt};
pub(crate) use key::recipient as recipient_of;
pub use key::{Key, PHRASE_WORDS, is_recipient};
pub use stub::{Stub, seal};

use crate::vault::{Language, SETTINGS_FILE, Settings};
use crate::{Error, Result};

/// The keys given for each vault, by the vault's folder as the system names it.
static KEYS: RwLock<Vec<(PathBuf, Key)>> = RwLock::new(Vec::new());

/// Changes each time a key is given or taken back: what was locked may open now.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Gives the core the key of the vault in `root`: its encrypted files open from now
/// on, in this process.
pub fn unlock(root: &Path, key: Key) {
    let root = canonical(root);
    let mut keys = KEYS.write().unwrap_or_else(PoisonError::into_inner);
    keys.retain(|(r, _)| *r != root);
    keys.push((root, key));
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// Takes back the key of the vault in `root`: its encrypted files are locked again.
pub fn lock(root: &Path) {
    let root = canonical(root);
    KEYS.write()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|(r, _)| *r != root);
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// The key given for the vault in `root`, if any.
#[must_use]
pub fn key(root: &Path) -> Option<Key> {
    let root = canonical(root);
    KEYS.read()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(r, _)| *r == root)
        .map(|(_, k)| k.clone())
}

/// A number that changes each time a key is given or taken back, for caches that
/// keep what they could not read.
#[must_use]
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// What the settings of one vault say about encryption.
#[derive(Debug)]
pub(crate) struct Sealing {
    recipient: Option<String>,
    encrypted: Vec<String>,
    journals: Vec<String>,
    language: Language,
    labels: HashMap<String, String>,
}

impl Sealing {
    fn of(settings: &Settings) -> Self {
        Self {
            recipient: settings.recipient().map(str::to_owned),
            encrypted: settings.encrypted().to_vec(),
            journals: settings.encrypted_journals().to_vec(),
            language: settings.language(),
            labels: settings
                .categories()
                .iter()
                .filter_map(|(name, c)| Some((name.clone(), c.label.clone()?)))
                .collect(),
        }
    }

    /// The public key to encrypt a file of `category` to, when that category is
    /// encrypted.
    pub(crate) fn to(&self, category: &str) -> Option<&str> {
        self.recipient
            .as_deref()
            .filter(|_| self.encrypted.iter().any(|c| c == category))
    }

    /// The public key to encrypt the journal's records of `source` to, when they are.
    pub(crate) fn journal_to(&self, source: &str) -> Option<&str> {
        self.recipient
            .as_deref()
            .filter(|_| self.journals.iter().any(|s| s == source))
    }

    /// `plain`, a file of `category`, as written encrypted.
    pub(crate) fn seal(&self, plain: &str, clear: [&str; 3], to: &str) -> Result<String> {
        let category = clear[2];
        let label = self.labels.get(category).map_or_else(
            || crate::rights::category_label(category, self.language),
            Clone::clone,
        );
        seal(plain, clear, &label, self.language, to)
    }
}

/// Settings by vault folder, with the settings file's size and date when read.
type Cache = HashMap<PathBuf, (Option<(u64, SystemTime)>, Arc<Sealing>)>;

static SEALINGS: Mutex<Option<Cache>> = Mutex::new(None);

/// What the vault that holds `path` says about encryption; `None` when `path` is in no
/// vault, or its vault encrypts nothing.
///
/// # Errors
///
/// Errors of [`Settings::read`] for the vault's settings.
pub(crate) fn sealing(path: &Path) -> Result<Option<Arc<Sealing>>> {
    match vault_root(path) {
        Some(root) => sealing_in(&root),
        None => Ok(None),
    }
}

/// What the vault in `root` says about encryption; `None` when it encrypts nothing or
/// is not a vault.
///
/// # Errors
///
/// Errors of [`Settings::read`] for the vault's settings.
pub(crate) fn sealing_in(root: &Path) -> Result<Option<Arc<Sealing>>> {
    let root = root.to_owned();
    let settings_path = root.join(SETTINGS_FILE);
    let stamp = std::fs::metadata(&settings_path)
        .ok()
        .and_then(|m| Some((m.len(), m.modified().ok()?)));
    {
        let cache = SEALINGS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((seen, sealing)) = cache.as_ref().and_then(|c| c.get(&root))
            && stamp.is_some()
            && *seen == stamp
        {
            return Ok(Some(sealing.clone()).filter(|s| s.recipient.is_some()));
        }
    }
    if stamp.is_none() {
        return Ok(None);
    }
    let settings = Settings::read(&settings_path)?;
    let sealing = Arc::new(Sealing::of(&settings));
    SEALINGS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(root, (stamp, sealing.clone()));
    Ok(Some(sealing).filter(|s| s.recipient.is_some()))
}

/// Forgets the settings read so far: the next write reads them again.
pub(crate) fn forget_settings() {
    *SEALINGS.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// The folder of the vault that holds `path`: the nearest folder above it with
/// `.ipse/vault.toml`.
pub(crate) fn vault_root(path: &Path) -> Option<PathBuf> {
    let mut dir = path.parent();
    while let Some(d) = dir {
        let here = if d.as_os_str().is_empty() {
            Path::new(".")
        } else {
            d
        };
        if here.join(SETTINGS_FILE).is_file() {
            return Some(here.to_owned());
        }
        dir = d.parent();
    }
    None
}

/// The text of the memory file at `path` as read from disk: `text` itself, or, for
/// an encrypted file, the original file decrypted in memory.
///
/// # Errors
///
/// [`Error::Locked`] when the file is encrypted and its vault's key was not given;
/// [`Error::Invalid`] when it does not decrypt with that key.
pub fn open<'t>(path: &Path, text: &'t str) -> Result<std::borrow::Cow<'t, str>> {
    let Some(stub) = Stub::find(text) else {
        return Ok(std::borrow::Cow::Borrowed(text));
    };
    let key = vault_root(path)
        .and_then(|root| key(&root))
        .ok_or_else(|| Error::Locked {
            path: path.to_owned(),
        })?;
    stub.open(&key)
        .map(std::borrow::Cow::Owned)
        .map_err(|problem| Error::Invalid {
            path: path.to_owned(),
            line: None,
            problem: format!(
                "{problem}. Ipse leaves it as it is; its last good version is in the history."
            ),
        })
}

/// True when `text` is an encrypted memory file.
#[must_use]
pub fn is_sealed(text: &str) -> bool {
    Stub::find(text).is_some()
}

fn canonical(root: &Path) -> PathBuf {
    std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned())
}
