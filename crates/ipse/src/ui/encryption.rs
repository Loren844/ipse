//! Encrypting a sensitive category from the Connected AIs screen (decision 0021):
//! the recovery phrase shown once and three of its words asked back, the phrase given
//! on another computer, and the earlier versions of a category forgotten on request.

use std::sync::{Mutex, PoisonError};

use ipse_core::rights::Gateway;
use ipse_core::seal::{self, Key};
use ipse_core::vault::Vault;
use ipse_core::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::cmd::category::journals_for;
use crate::keychain::keep_key;

/// Whether this computer can open the encrypted categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) enum KeyState {
    /// Nothing was ever encrypted: the first category encrypted makes the key.
    None,
    /// The key is in this computer's keychain.
    Here,
    /// The memory has a key this computer does not: its recovery phrase is needed.
    Missing,
}

/// The state of the memory's key, for the vault `gateway` opened.
pub(crate) fn key_state(gateway: &Gateway) -> KeyState {
    if gateway.settings().recipient().is_none() {
        KeyState::None
    } else if seal::key(gateway.vault().root()).is_some() {
        KeyState::Here
    } else {
        KeyState::Missing
    }
}

/// A new recovery phrase, shown once, and the three words asked back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct PhraseView {
    /// The 24 words, in order.
    words: Vec<String>,
    /// The positions asked back, from 1.
    ask: Vec<usize>,
}

#[derive(Deserialize)]
struct EncryptBody {
    category: String,
    /// The words asked back, by position, for a new key.
    #[serde(default)]
    words: Vec<(usize, String)>,
}

#[derive(Deserialize)]
struct CategoryBody {
    category: String,
}

#[derive(Deserialize)]
struct PhraseBody {
    phrase: String,
}

/// `POST /api/encryption/<action>`: `phrase` makes a new key and shows its phrase,
/// `encrypt` and `decrypt` a category, `unlock` gives the phrase on this computer,
/// `forget` rewrites a category's earlier versions out of the history. Answers the
/// Connected AIs screen, or the phrase. `None` for an unknown action.
///
/// # Errors
///
/// [`Error::Refused`] with the reason in plain words: the words or the phrase are
/// wrong, the category cannot be encrypted, the key is missing; errors writing.
pub(crate) fn change(
    gateway: &mut Gateway,
    pending: &Mutex<Option<Key>>,
    action: &str,
    body: &[u8],
) -> Result<Option<Vec<u8>>> {
    let root = gateway.vault().root().to_owned();
    match action {
        "phrase" => {
            if gateway.settings().recipient().is_some() {
                return Err(Error::Refused(
                    "This memory already has its recovery phrase.".to_owned(),
                ));
            }
            let key = Key::generate();
            let view = PhraseView {
                words: key.phrase().iter().map(|w| (*w).to_owned()).collect(),
                ask: Key::positions_to_ask().to_vec(),
            };
            *pending.lock().unwrap_or_else(PoisonError::into_inner) = Some(key);
            return Ok(Some(to_json(&view)));
        }
        "encrypt" => {
            let body: EncryptBody = read_body(body)?;
            let key = match key_state(gateway) {
                KeyState::Here => seal::key(&root).ok_or_else(missing)?,
                KeyState::Missing => return Err(missing()),
                KeyState::None => {
                    let key = pending
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .clone()
                        .ok_or_else(|| {
                            Error::Refused("Show the recovery phrase first.".to_owned())
                        })?;
                    let words: Vec<(usize, &str)> =
                        body.words.iter().map(|(at, w)| (*at, w.as_str())).collect();
                    if words.len() < 3 || !key.has_words(&words) {
                        return Err(Error::Refused(
                            "These words are not those of the phrase.".to_owned(),
                        ));
                    }
                    key
                }
            };
            keep_key(&key)?;
            let mut vault = Vault::open(&root)?;
            seal::encrypt(&mut vault, &body.category, &key, &journals_for(&root))?;
            *pending.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
        "decrypt" => {
            let body: CategoryBody = read_body(body)?;
            if key_state(gateway) == KeyState::Missing {
                return Err(missing());
            }
            let mut vault = Vault::open(&root)?;
            seal::decrypt(&mut vault, &body.category, &journals_for(&root))?;
        }
        "unlock" => {
            let body: PhraseBody = read_body(body)?;
            let key = Key::from_phrase(&body.phrase)?;
            if gateway.settings().recipient() != Some(key.recipient().as_str()) {
                return Err(Error::Refused(
                    "This recovery phrase is not the one of this memory.".to_owned(),
                ));
            }
            keep_key(&key)?;
            seal::unlock(&root, key);
        }
        "forget" => {
            let body: CategoryBody = read_body(body)?;
            let vault = Vault::open(&root)?;
            seal::forget_history(&vault, &body.category)?;
        }
        _ => return Ok(None),
    }
    gateway.refresh()?;
    super::ais::view(gateway).map(|v| Some(to_json(&v)))
}

fn missing() -> Error {
    Error::Refused(
        "This computer does not have the key of this memory yet: give your recovery phrase first."
            .to_owned(),
    )
}

fn read_body<T: for<'de> Deserialize<'de>>(body: &[u8]) -> Result<T> {
    serde_json::from_slice(body)
        .map_err(|_| Error::Refused("The request could not be read.".to_owned()))
}

fn to_json(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_default()
}
