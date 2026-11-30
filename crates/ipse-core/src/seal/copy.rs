//! A copy of a memory with every encrypted file in clear, for the person who leaves
//! Ipse (decision 0021, `ipse decrypt --all`).

use std::path::{Path, PathBuf};

use super::{Key, Stub, unlock};
use crate::vault::{SETTINGS_FILE, Settings, write_atomic};
use crate::{Error, Result};

/// What [`decrypted_copy`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    /// Files copied, in all.
    pub files: usize,
    /// Encrypted files written in clear, relative to the copy.
    pub decrypted: Vec<PathBuf>,
    /// Journal sources written in clear.
    pub sources: Vec<String>,
}

/// What is not copied: the history (whose versions of encrypted files stay
/// encrypted), and what Ipse rebuilds.
const LEFT_OUT: [&str; 3] = [".git", ".ipse/index", ".ipse/write.lock"];

/// Copies the memory in `root` to `to`, a folder that does not exist yet or is empty,
/// with every encrypted file and journal in clear, decrypted with `key`; the copy's
/// settings encrypt nothing. The history is not copied.
///
/// # Errors
///
/// [`Error::Refused`] when `to` is inside the memory or not empty, or `key` is not
/// this memory's; [`Error::Invalid`] when an encrypted file does not open (the copy
/// stops there); [`Error::Io`] when a file cannot be read or written.
pub fn decrypted_copy(root: &Path, to: &Path, key: &Key) -> Result<Copied> {
    let settings = Settings::read(&root.join(SETTINGS_FILE))?;
    if settings.recipient().is_some_and(|r| r != key.recipient()) {
        return Err(Error::Refused(
            "This recovery phrase is not the one of this memory.".to_owned(),
        ));
    }
    let (from, target) = (canonical(root), canonical(to));
    if target.starts_with(&from) {
        return Err(Error::Refused(
            "Write the copy outside the memory's folder.".to_owned(),
        ));
    }
    match std::fs::read_dir(to).map(|mut entries| entries.next().is_some()) {
        Ok(true) => {
            return Err(Error::Refused(format!(
                "{} is not empty: choose a new or empty folder.",
                to.display()
            )));
        }
        Ok(false) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(Error::Io {
                action: "read",
                path: to.to_owned(),
                source,
            });
        }
    }

    let mut copied = Copied {
        files: 0,
        decrypted: Vec::new(),
        sources: Vec::new(),
    };
    copy_dir(root, root, to, key, &mut copied)?;
    let copy_settings = to.join(SETTINGS_FILE);
    let clear = match settings.recipient() {
        Some(recipient) => Settings::set_encrypted(&copy_settings, recipient, &[], &[])?,
        None => settings,
    };
    unlock(to, key.clone());
    copied.sources = super::journal::switch(to, &clear)?;
    copied.decrypted.sort();
    Ok(copied)
}

fn copy_dir(root: &Path, dir: &Path, to: &Path, key: &Key, out: &mut Copied) -> Result<()> {
    let io = |action, path: &Path, source| Error::Io {
        action,
        path: path.to_owned(),
        source,
    };
    let entries = std::fs::read_dir(dir).map_err(|e| io("read", dir, e))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let relative = path.strip_prefix(root).unwrap_or(&path);
        if LEFT_OUT.iter().any(|l| relative == Path::new(l)) {
            continue;
        }
        let target = to.join(relative);
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| io("create", &target, e))?;
            copy_dir(root, &path, to, key, out)?;
        } else if kind.is_file() {
            let bytes = std::fs::read(&path).map_err(|e| io("read", &path, e))?;
            let opened = std::str::from_utf8(&bytes)
                .ok()
                .and_then(Stub::find)
                .map(|stub| stub.open(key));
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| io("create", parent, e))?;
            }
            match opened {
                Some(Ok(plain)) => {
                    write_atomic(&target, plain.as_bytes())?;
                    out.decrypted.push(relative.to_owned());
                }
                Some(Err(problem)) => {
                    return Err(Error::Invalid {
                        path: path.clone(),
                        line: None,
                        problem: format!("{problem}: the copy stops here"),
                    });
                }
                None => write_atomic(&target, &bytes)?,
            }
            out.files += 1;
        }
    }
    Ok(())
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        // A folder not created yet: its parent, as the system names it, and its name.
        match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => std::fs::canonicalize(parent)
                .unwrap_or_else(|_| parent.to_owned())
                .join(name),
            _ => path.to_owned(),
        }
    })
}
