//! `ipse export <file.zip>`: the memory's folder in one `.zip`, to back it up or to move
//! it (issue #267). It holds the memory as it is, its history (`.git`) included, without
//! what Ipse rebuilds by itself: the search index and the write lock. Once unzipped, it
//! opens as any memory folder.
//!
//! The secrets of the sources are in the system keychain (or the server's secrets
//! file), never in the memory: the export carries none, and says which followed sources
//! will need theirs again.

use std::fs::File;
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};

use ipse_core::connector::Instances;
use ipse_core::vault::Vault;
use ipse_core::{Error, Result};
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

/// Where the guide says how to back up a memory.
pub(crate) const BACKUPS_GUIDE: &str =
    "https://github.com/Loren844/ipse/blob/main/docs/guide/install.md#back-up-your-memory";

/// What Ipse rebuilds by itself, left out of the export: paths relative to the memory,
/// with `/` between folders.
const REBUILT: [&str; 2] = [".ipse/index", ".ipse/write.lock"];

/// Files that are only a system's scratch, wherever they are.
const SCRATCH: [&str; 2] = [".DS_Store", "Thumbs.db"];

/// What an export wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Exported {
    /// The `.zip` written.
    pub(crate) path: PathBuf,
    /// Its size, in bytes.
    pub(crate) bytes: u64,
    /// How many files it holds.
    pub(crate) files: usize,
    /// The followed sources whose secret stays behind: each needs it again where the
    /// export is opened.
    pub(crate) sources: Vec<String>,
}

/// Exports the memory in `vault` (the current folder by default) to `file`, and says
/// where it is.
///
/// # Errors
///
/// Errors of [`Vault::open`] and [`write()`].
pub(crate) fn run(vault: Option<PathBuf>, file: &Path) -> Result<()> {
    let vault = Vault::open(&vault.unwrap_or_else(|| PathBuf::from(".")))?;
    let exported = write(vault.root(), file)?;
    println!(
        "Exported {} files to {} ({}).",
        exported.files,
        exported.path.display(),
        size(exported.bytes)
    );
    if !exported.sources.is_empty() {
        println!(
            "The secrets of your sources stay in this computer's keychain: once the export is \
             opened elsewhere, connect these again: {}.",
            exported.sources.join(", ")
        );
    }
    println!("Unzip it and open the folder as a memory. Backing up: {BACKUPS_GUIDE}");
    Ok(())
}

/// Writes the memory at `root` to the `.zip` at `file`, replacing it: written beside it
/// first, then put in its place, so that a failed export never leaves half a file under
/// that name.
///
/// # Errors
///
/// [`Error::Refused`] when `file` is inside the memory (the export would hold itself);
/// [`Error::Io`] when a file cannot be read or the `.zip` written.
pub(crate) fn write(root: &Path, file: &Path) -> Result<Exported> {
    let root = root.canonicalize().map_err(|source| Error::Io {
        action: "read",
        path: root.to_path_buf(),
        source,
    })?;
    let folder = file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let folder = folder.canonicalize().map_err(|source| Error::Io {
        action: "write to",
        path: folder.to_path_buf(),
        source,
    })?;
    if folder.starts_with(&root) {
        return Err(Error::Refused(
            "Choose a place outside the memory's folder for the export: it would hold itself."
                .to_owned(),
        ));
    }
    let name = file.file_name().ok_or_else(|| {
        Error::Refused("Give the export a file name, like memory.zip.".to_owned())
    })?;
    let path = folder.join(name);
    let partial = folder.join(format!(".{}.partial", name.to_string_lossy()));
    let files = match zip_folder(&root, &partial) {
        Ok(files) => files,
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            return Err(error);
        }
    };
    std::fs::rename(&partial, &path).map_err(|source| {
        let _ = std::fs::remove_file(&partial);
        Error::Io {
            action: "write",
            path: path.clone(),
            source,
        }
    })?;
    let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
    // A list that cannot be read only leaves out the reminder.
    let sources = Instances::load(&root)
        .map(|i| i.list().iter().map(|i| i.name.clone()).collect())
        .unwrap_or_default();
    Ok(Exported {
        path,
        bytes,
        files,
        sources,
    })
}

/// Zips every file under `root` but what Ipse rebuilds into `out`; returns how many.
fn zip_folder(root: &Path, out: &Path) -> Result<usize> {
    let io = |action: &'static str, path: &Path| {
        let path = path.to_path_buf();
        move |source| Error::Io {
            action,
            path,
            source,
        }
    };
    let file = File::create(out).map_err(io("create", out))?;
    let mut zip = ZipWriter::new(BufWriter::new(file));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut files = 0;
    // Depth first, folders in name order: the same memory gives the same listing.
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&dir)
            .map_err(io("read", &dir))?
            .filter_map(std::result::Result::ok)
            .collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries.into_iter().rev() {
            let path = entry.path();
            let Some(name) = inside(root, &path) else {
                continue;
            };
            if REBUILT.contains(&name.as_str())
                || SCRATCH.contains(&entry.file_name().to_string_lossy().as_ref())
            {
                continue;
            }
            // A link is not followed: it could lead out of the memory.
            let kind = entry.file_type().map_err(io("read", &path))?;
            if kind.is_dir() {
                zip.add_directory(format!("{name}/"), options)
                    .map_err(|e| zip_error(out, e))?;
                stack.push(path);
            } else if kind.is_file() {
                let len = entry.metadata().map_or(0, |m| m.len());
                zip.start_file(&name, options.large_file(len >= u64::from(u32::MAX)))
                    .map_err(|e| zip_error(out, e))?;
                let mut source = File::open(&path).map_err(io("read", &path))?;
                std::io::copy(&mut source, &mut zip).map_err(io("read", &path))?;
                files += 1;
            }
        }
    }
    let mut written = zip.finish().map_err(|e| zip_error(out, e))?;
    written.flush().map_err(io("write", out))?;
    written.get_ref().sync_all().map_err(io("write", out))?;
    Ok(files)
}

/// The path of `path` inside `root`, with `/` between folders; `None` when it is not
/// valid Unicode, which a `.zip` cannot name portably.
fn inside(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let parts: Option<Vec<&str>> = relative
        .components()
        .map(|c| c.as_os_str().to_str())
        .collect();
    Some(parts?.join("/"))
}

fn zip_error(path: &Path, error: zip::result::ZipError) -> Error {
    Error::Io {
        action: "write",
        path: path.to_path_buf(),
        source: std::io::Error::other(error),
    }
}

/// A size as people read it: `7.4 MB`.
pub(crate) fn size(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)] // a size shown to one decimal
    let value = bytes as f64;
    if bytes < 1000 {
        format!("{bytes} bytes")
    } else if bytes < 1_000_000 {
        format!("{:.0} kB", value / 1e3)
    } else if bytes < 1_000_000_000 {
        format!("{:.1} MB", value / 1e6)
    } else {
        format!("{:.1} GB", value / 1e9)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_as_people_read_them() {
        assert_eq!(size(12), "12 bytes");
        assert_eq!(size(12_345), "12 kB");
        assert_eq!(size(7_412_000), "7.4 MB");
        assert_eq!(size(2_100_000_000), "2.1 GB");
    }

    #[test]
    fn an_export_inside_the_memory_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("memory");
        std::fs::create_dir_all(root.join(".ipse/index")).unwrap();
        std::fs::write(root.join("note.md"), "x").unwrap();
        let refused = write(&root, &root.join("memory.zip"));
        assert!(matches!(refused, Err(Error::Refused(_))), "{refused:?}");
        assert!(!root.join("memory.zip").exists());
    }

    #[test]
    fn what_ipse_rebuilds_stays_out() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("memory");
        std::fs::create_dir_all(root.join(".ipse/index")).unwrap();
        std::fs::create_dir_all(root.join("people")).unwrap();
        std::fs::write(root.join(".ipse/index/search.bin"), "index").unwrap();
        std::fs::write(root.join(".ipse/write.lock"), "").unwrap();
        std::fs::write(root.join(".ipse/vault.toml"), "language = \"fr\"").unwrap();
        std::fs::write(root.join("people/ada.md"), "# Ada").unwrap();
        std::fs::write(root.join("people/.DS_Store"), "").unwrap();
        let out = dir.path().join("out.zip");
        let exported = write(&root, &out).unwrap();
        assert_eq!(exported.files, 2);
        assert!(exported.sources.is_empty());
        let mut archive = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        let mut names: Vec<String> = (0..archive.len())
            .map(|i| archive.by_index(i).unwrap().name().unwrap().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [".ipse/", ".ipse/vault.toml", "people/", "people/ada.md"]
        );
        let mut text = String::new();
        std::io::Read::read_to_string(&mut archive.by_name("people/ada.md").unwrap(), &mut text)
            .unwrap();
        assert_eq!(text, "# Ada");
        assert!(!dir.path().join(".out.zip.partial").exists());
    }
}
