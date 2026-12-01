//! What an encrypted file looks like on disk: a short front matter in clear, one
//! sentence for whoever opens it elsewhere, then the whole original file in one age
//! block (decision 0021, "The file's shape").

use std::io::{Read as _, Write as _};
use std::iter;

use age::armor::{ArmoredReader, ArmoredWriter, Format};

use super::key::{Key, recipient};
use crate::vault::Language;
use crate::{Error, Result};

/// The front-matter line that marks an encrypted file.
const MARK: &str = "encrypted: age";

/// The first line of the age block.
const BEGIN: &str = "-----BEGIN AGE ENCRYPTED FILE-----";

/// The last line of the age block.
const END: &str = "-----END AGE ENCRYPTED FILE-----";

/// The keys kept in clear, in this order.
const CLEAR_KEYS: [&str; 3] = ["id", "type", "category"];

/// An encrypted file, as read: what its front matter says in clear, and its block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stub<'t> {
    /// The file's identifier, as written in clear.
    pub id: &'t str,
    /// Its type, as written in clear.
    pub file_type: &'t str,
    /// Its category, as written in clear.
    pub category: &'t str,
    block: &'t str,
}

impl<'t> Stub<'t> {
    /// Reads `text` as an encrypted file; `None` when it is not one: a file whose front
    /// matter does not say `encrypted: age`, or that has no age block.
    #[must_use]
    pub fn find(text: &'t str) -> Option<Self> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let rest = text
            .strip_prefix("---\n")
            .or_else(|| text.strip_prefix("---\r\n"))?;
        let mut front = "";
        let mut offset = 0;
        for line in rest.split_inclusive('\n') {
            if line.trim_end() == "---" {
                front = &rest[..offset];
                offset += line.len();
                break;
            }
            offset += line.len();
        }
        if !front.lines().any(|l| l.trim_end() == MARK) {
            return None;
        }
        let value = |key: &str| {
            front.lines().find_map(|l| {
                l.strip_prefix(key)
                    .and_then(|v| v.strip_prefix(':'))
                    .map(str::trim)
            })
        };
        let body = &rest[offset..];
        let start = body.find(BEGIN)?;
        let end = body[start..].find(END)? + start + END.len();
        Some(Self {
            id: value("id")?,
            file_type: value("type")?,
            category: value("category")?,
            block: &body[start..end],
        })
    }

    /// The original file, decrypted in memory with `key`.
    ///
    /// # Errors
    ///
    /// A problem to report, without the file's path: the block is damaged or was not
    /// encrypted to this key, or what it holds is not text.
    pub fn open(&self, key: &Key) -> std::result::Result<String, &'static str> {
        let reader = ArmoredReader::new(self.block.as_bytes());
        let decryptor = age::Decryptor::new_buffered(reader)
            .map_err(|_| "the encrypted block of this file is damaged")?;
        let mut stream = decryptor
            .decrypt(iter::once(key.identity() as &dyn age::Identity))
            .map_err(|_| "this file cannot be opened with the key of this memory")?;
        let mut plain = Vec::with_capacity(self.block.len());
        stream
            .read_to_end(&mut plain)
            .map_err(|_| "the encrypted block of this file is damaged")?;
        String::from_utf8(plain).map_err(|_| "the encrypted block does not hold text")
    }
}

/// The text of `plain`, a whole memory file, encrypted to `to` (`age1…`): its `id`,
/// `type` and `category` in clear, a sentence in `language`, then the age block.
///
/// # Errors
///
/// [`Error::Refused`] when `to` is not a public key, or encryption fails.
pub fn seal(
    plain: &str,
    clear: [&str; 3],
    label: &str,
    language: Language,
    to: &str,
) -> Result<String> {
    let recipient = recipient(to)?;
    let failed = || Error::Refused("Ipse could not encrypt this file.".to_owned());
    let encryptor = age::Encryptor::with_recipients(iter::once(&recipient as &dyn age::Recipient))
        .map_err(|_| failed())?;
    let mut armored = Vec::with_capacity(plain.len() * 4 / 3 + 400);
    let mut writer = encryptor
        .wrap_output(
            ArmoredWriter::wrap_output(&mut armored, Format::AsciiArmor).map_err(|_| failed())?,
        )
        .map_err(|_| failed())?;
    writer.write_all(plain.as_bytes()).map_err(|_| failed())?;
    writer
        .finish()
        .and_then(ArmoredWriter::finish)
        .map_err(|_| failed())?;
    // age ends armored lines with the platform's line ending: the same file on every
    // computer, so a memory synced between Windows and macOS does not change.
    let block = String::from_utf8(armored)
        .map_err(|_| failed())?
        .replace("\r\n", "\n");

    let mut out = String::with_capacity(block.len() + 300);
    out.push_str("---\n");
    for (key, value) in CLEAR_KEYS.iter().zip(clear) {
        out.push_str(key);
        out.push_str(": ");
        out.push_str(value);
        out.push('\n');
    }
    out.push_str(MARK);
    out.push_str("\n---\n");
    out.push_str(&sentence(label, language));
    out.push_str("\n\n");
    out.push_str(block.trim_end());
    out.push('\n');
    Ok(out)
}

/// The sentence an encrypted file shows in Obsidian, in the vault's language.
fn sentence(label: &str, language: Language) -> String {
    match language {
        Language::Fr => format!(
            "Ce fichier est chiffré par Ipse (catégorie {label}). Ouvrez-le dans Ipse pour le lire."
        ),
        _ => format!(
            "This file is encrypted by Ipse (category {label}). Open it in Ipse to read it."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: &str = "---\nid: 01jc0000000000000000000000\ntype: person\ncategory: health\ncreated: 2026-11-01T10:00:00+01:00\nupdated: 2026-11-01T10:00:00+01:00\nname: Dr Martin\n---\n\n## Faits\n\n- Cardiologue.\n";

    fn sealed(key: &Key) -> String {
        seal(
            PLAIN,
            ["01jc0000000000000000000000", "person", "health"],
            "Santé",
            Language::Fr,
            &key.recipient(),
        )
        .unwrap()
    }

    #[test]
    fn a_sealed_file_opens_with_its_key_only() {
        let key = Key::generate();
        let text = sealed(&key);
        assert!(text.starts_with(
            "---\nid: 01jc0000000000000000000000\ntype: person\ncategory: health\nencrypted: age\n---\nCe fichier est chiffré par Ipse (catégorie Santé)."
        ), "{text}");
        assert!(!text.contains("Martin") && !text.contains("Cardiologue"));
        assert!(text.ends_with("-----END AGE ENCRYPTED FILE-----\n"));

        let stub = Stub::find(&text).unwrap();
        assert_eq!(
            (stub.id, stub.file_type, stub.category),
            ("01jc0000000000000000000000", "person", "health")
        );
        assert_eq!(stub.open(&key).unwrap(), PLAIN);
        assert!(stub.open(&Key::generate()).is_err());
    }

    #[test]
    fn a_damaged_block_is_reported() {
        let key = Key::generate();
        let text = sealed(&key);
        let at = text.find(BEGIN).unwrap() + BEGIN.len() + 10;
        let mut damaged = text.clone();
        damaged.replace_range(at..=at, if &text[at..=at] == "A" { "B" } else { "A" });
        let stub = Stub::find(&damaged).unwrap();
        assert!(stub.open(&key).is_err());
    }

    #[test]
    fn plain_files_are_not_stubs() {
        assert!(Stub::find(PLAIN).is_none());
        assert!(Stub::find("no front matter").is_none());
        assert!(
            Stub::find(
                "---\nid: x\ntype: person\ncategory: health\nencrypted: age\n---\nno block\n"
            )
            .is_none()
        );
    }

    #[test]
    fn the_standard_age_reader_opens_it() {
        let key = Key::generate();
        let text = sealed(&key);
        let block = &text[text.find(BEGIN).unwrap()..];
        let plain = age::decrypt(key.identity(), block.as_bytes()).unwrap();
        assert_eq!(String::from_utf8(plain).unwrap(), PLAIN);
    }
}
