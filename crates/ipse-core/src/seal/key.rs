//! The key of a memory: an age X25519 identity, and its recovery phrase of 24 words.

use std::fmt;
use std::str::FromStr as _;

use age::secrecy::ExposeSecret as _;
use age::x25519::{Identity, Recipient};
use bech32::{Bech32, Hrp};

use crate::{Error, Result};

/// Words of a recovery phrase.
pub const PHRASE_WORDS: usize = 24;

/// The prefix age writes a secret key with, in lower case.
const SECRET_PREFIX: &str = "age-secret-key-";

/// The key of one memory: encrypts and decrypts the files of the categories the
/// person chose (decision 0021).
///
/// Its `Debug` form never shows the secret.
#[derive(Clone)]
pub struct Key {
    identity: Identity,
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Key")
            .field("recipient", &self.recipient())
            .finish_non_exhaustive()
    }
}

impl Key {
    /// A new key, from the system's random generator.
    #[must_use]
    pub fn generate() -> Self {
        Self {
            identity: Identity::generate(),
        }
    }

    /// The key that a recovery phrase writes. Case, extra spaces and line breaks
    /// between words do not matter.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`], saying which word is wrong when one is not in the list, or
    /// that the words do not make a phrase Ipse wrote.
    pub fn from_phrase(phrase: &str) -> Result<Self> {
        let words: Vec<String> = phrase.split_whitespace().map(str::to_lowercase).collect();
        if words.len() != PHRASE_WORDS {
            return Err(Error::Refused(format!(
                "A recovery phrase has {PHRASE_WORDS} words; these are {}.",
                words.len()
            )));
        }
        let list = bip39::Language::English.word_list();
        if let Some(at) = words.iter().position(|w| !list.contains(&w.as_str())) {
            return Err(Error::Refused(format!(
                "Word {} of the recovery phrase is not one Ipse writes: check its spelling.",
                at + 1
            )));
        }
        let mnemonic =
            bip39::Mnemonic::parse_in_normalized(bip39::Language::English, &words.join(" "))
                .map_err(|_| {
                    Error::Refused(
                        "These words are not a recovery phrase Ipse wrote: check their order."
                            .to_owned(),
                    )
                })?;
        let (entropy, len) = mnemonic.to_entropy_array();
        let bytes: [u8; 32] = entropy
            .get(..len)
            .and_then(|e| e.try_into().ok())
            .ok_or_else(|| Error::Refused("This recovery phrase is too short.".to_owned()))?;
        Self::from_bytes(bytes)
    }

    /// The key as the system keychain keeps it: `AGE-SECRET-KEY-1…`, the form the
    /// standard `age` command reads too.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] when `text` is not such a key.
    pub fn from_secret(text: &str) -> Result<Self> {
        Identity::from_str(text.trim())
            .map(|identity| Self { identity })
            .map_err(|_| {
                Error::Refused("The key of this memory in the keychain is damaged.".to_owned())
            })
    }

    /// The key as the keychain keeps it; see [`Key::from_secret`].
    #[must_use]
    pub fn secret(&self) -> String {
        self.identity.to_string().expose_secret().to_owned()
    }

    /// The public key files are encrypted to, `age1…`. Not a secret.
    #[must_use]
    pub fn recipient(&self) -> String {
        self.identity.to_public().to_string()
    }

    /// The recovery phrase: the key itself, in 24 words of BIP-39's English list.
    #[must_use]
    pub fn phrase(&self) -> Vec<&'static str> {
        let bytes = self.bytes();
        bip39::Mnemonic::from_entropy(&bytes)
            .map(|m| m.words().collect())
            .unwrap_or_default()
    }

    /// Three positions of the phrase, from 1 and in order, to ask back before anything
    /// is encrypted: proof that the phrase was written down.
    #[must_use]
    pub fn positions_to_ask() -> [usize; 3] {
        let mut picked: Vec<usize> = Vec::with_capacity(3);
        let mut bytes = [0_u8; 16];
        while picked.len() < 3 {
            if getrandom::fill(&mut bytes).is_err() {
                return [3, 11, 20];
            }
            for b in bytes {
                let at = usize::from(b) % PHRASE_WORDS + 1;
                if picked.len() < 3 && !picked.contains(&at) {
                    picked.push(at);
                }
            }
        }
        picked.sort_unstable();
        [picked[0], picked[1], picked[2]]
    }

    /// True when each `(position, word)` given back is the word of the phrase at that
    /// position (from 1), case and spaces aside.
    #[must_use]
    pub fn has_words(&self, given: &[(usize, &str)]) -> bool {
        let phrase = self.phrase();
        !given.is_empty()
            && given.iter().all(|(at, word)| {
                at.checked_sub(1)
                    .and_then(|i| phrase.get(i))
                    .is_some_and(|w| w.eq_ignore_ascii_case(word.trim()))
            })
    }

    pub(crate) fn identity(&self) -> &Identity {
        &self.identity
    }

    fn bytes(&self) -> [u8; 32] {
        let secret = self.identity.to_string();
        bech32::decode(&secret.expose_secret().to_lowercase())
            .ok()
            .and_then(|(_, data)| data.try_into().ok())
            .unwrap_or([0; 32])
    }

    fn from_bytes(bytes: [u8; 32]) -> Result<Self> {
        let hrp = Hrp::parse(SECRET_PREFIX)
            .map_err(|_| Error::Refused("cannot write the key".to_owned()))?;
        let text = bech32::encode::<Bech32>(hrp, &bytes)
            .map_err(|_| Error::Refused("cannot write the key".to_owned()))?;
        Self::from_secret(&text.to_uppercase())
    }
}

/// True when `text` is an age public key, `age1…`.
#[must_use]
pub fn is_recipient(text: &str) -> bool {
    Recipient::from_str(text).is_ok()
}

pub(crate) fn recipient(text: &str) -> Result<Recipient> {
    Recipient::from_str(text).map_err(|_| {
        Error::Refused(
            "The `recipient` key of the settings is not the public key Ipse wrote.".to_owned(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phrase_gives_the_key_back() {
        let key = Key::generate();
        let phrase = key.phrase();
        assert_eq!(phrase.len(), PHRASE_WORDS);
        let again = Key::from_phrase(&phrase.join(" ")).unwrap();
        assert_eq!(again.secret(), key.secret());
        assert_eq!(again.recipient(), key.recipient());

        let messy = format!("  {}\n", phrase.join("  ").to_uppercase());
        assert_eq!(Key::from_phrase(&messy).unwrap().secret(), key.secret());
    }

    #[test]
    fn a_wrong_phrase_says_what_is_wrong() {
        let key = Key::generate();
        let mut words = key.phrase();
        let short = Key::from_phrase(&words[..23].join(" ")).unwrap_err();
        assert!(short.to_string().contains("24 words"), "{short}");

        words[4] = "notaword";
        let typo = Key::from_phrase(&words.join(" ")).unwrap_err();
        assert!(typo.to_string().contains("Word 5"), "{typo}");

        // Words of the list whose checksum does not hold.
        let wrong = Key::from_phrase(&["abandon"; 24].join(" ")).unwrap_err();
        assert!(wrong.to_string().contains("order"), "{wrong}");
        let right = format!("{} art", ["abandon"; 23].join(" "));
        assert!(Key::from_phrase(&right).is_ok());
    }

    #[test]
    fn three_words_are_asked_back() {
        let key = Key::generate();
        let at = Key::positions_to_ask();
        assert!(at[0] < at[1] && at[1] < at[2] && at[0] >= 1 && at[2] <= PHRASE_WORDS);
        let phrase = key.phrase();
        let given: Vec<(usize, &str)> = at.iter().map(|&i| (i, phrase[i - 1])).collect();
        assert!(key.has_words(&given));
        let wrong: Vec<(usize, &str)> = at.iter().map(|&i| (i, "notaword")).collect();
        assert!(!key.has_words(&wrong));
        assert!(!key.has_words(&[(0, "abandon")]));
        assert!(!key.has_words(&[]));
    }

    #[test]
    fn the_secret_is_ages_own_form() {
        let key = Key::generate();
        assert!(key.secret().starts_with("AGE-SECRET-KEY-1"));
        assert!(key.recipient().starts_with("age1"));
        assert!(is_recipient(&key.recipient()));
        assert!(!is_recipient("age1nope"));
        let again = Key::from_secret(&key.secret()).unwrap();
        assert_eq!(again.recipient(), key.recipient());
        assert!(!format!("{key:?}").contains("SECRET"));
    }
}
