//! The journal of a source whose records all go to encrypted categories: each record
//! is encrypted on its own line, `age:` then the age file in base64, so that a month
//! still grows one line at a time and is sealed as before (decision 0021).

use std::io::{Read as _, Write as _};
use std::iter;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use super::{Key, key, recipient_of};
use crate::journal::is_source_name;
use crate::vault::Settings;
use crate::{Error, Result};

/// The start of an encrypted record's line.
pub(crate) const PREFIX: &str = "age:";

/// `line`, one record's JSON without its line break, encrypted to `to`.
///
/// # Errors
///
/// [`Error::Refused`] when `to` is not a public key or encryption fails.
pub(crate) fn seal_line(line: &[u8], to: &str) -> Result<Vec<u8>> {
    let recipient = recipient_of(to)?;
    let failed = || Error::Refused("Ipse could not encrypt a record of the journal.".to_owned());
    let encryptor = age::Encryptor::with_recipients(iter::once(&recipient as &dyn age::Recipient))
        .map_err(|_| failed())?;
    let mut binary = Vec::with_capacity(line.len() + 200);
    let mut writer = encryptor.wrap_output(&mut binary).map_err(|_| failed())?;
    writer.write_all(line).map_err(|_| failed())?;
    writer.finish().map_err(|_| failed())?;
    let mut out = Vec::with_capacity(PREFIX.len() + binary.len() * 4 / 3 + 4);
    out.extend_from_slice(PREFIX.as_bytes());
    out.extend_from_slice(STANDARD.encode(&binary).as_bytes());
    Ok(out)
}

/// The record an encrypted line holds, or `None` when it does not decrypt with `key`.
pub(crate) fn open_line(line: &str, key: &Key) -> Option<String> {
    let binary = STANDARD
        .decode(line.strip_prefix(PREFIX)?.trim_end())
        .ok()?;
    let decryptor = age::Decryptor::new_buffered(binary.as_slice()).ok()?;
    let mut reader = decryptor
        .decrypt(iter::once(key.identity() as &dyn age::Identity))
        .ok()?;
    let mut out = String::with_capacity(binary.len());
    reader.read_to_string(&mut out).ok()?;
    Some(out)
}

/// Encrypts the journal of each source `settings` lists, and decrypts that of every
/// other source, month by month, sealed months included. Returns the sources whose
/// journal changed.
///
/// # Errors
///
/// [`Error::Locked`] when a record must be decrypted and the vault's key was not
/// given; [`Error::Io`] when a month cannot be read or written.
pub(crate) fn switch(root: &Path, settings: &Settings) -> Result<Vec<String>> {
    let journal = root.join("journal");
    let entries = match std::fs::read_dir(&journal) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(Error::Io {
                action: "read",
                path: journal,
                source,
            });
        }
    };
    let mut sources: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| is_source_name(name))
        .collect();
    sources.sort();
    let to = settings.recipient();
    let key = key(root);
    let mut changed = Vec::new();
    for source in sources {
        let seal_to = to.filter(|_| settings.encrypted_journals().contains(&source));
        let mut any = false;
        for segment in crate::journal::segments(&journal.join(&source))? {
            any |= crate::journal::rewrite_lines(&segment, |line| match seal_to {
                Some(to) if !line.starts_with(PREFIX.as_bytes()) => seal_line(line, to).map(Some),
                None if line.starts_with(PREFIX.as_bytes()) => {
                    let text = std::str::from_utf8(line).unwrap_or_default();
                    let key = key.as_ref().ok_or_else(|| Error::Locked {
                        path: journal.join(&source),
                    })?;
                    Ok(open_line(text, key).map(String::into_bytes))
                }
                _ => Ok(None),
            })?;
        }
        if any {
            changed.push(source);
        }
    }
    Ok(changed)
}
