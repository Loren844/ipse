//! A file the interface hands over, such as the memory's `.zip` (issue #267): the
//! window downloads it to a folder of its own in the system's temporary folder, then the
//! app asks where to keep it with the system's save dialog, moves it there, and tells
//! the page (`window.ipseApp.saved`, then an `ipse-app-saved` event).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use tauri::webview::DownloadEvent;
use tauri::{AppHandle, Manager as _, Runtime, Url, Webview};
use tauri_plugin_dialog::DialogExt as _;

/// The downloads under way: where each one is written, by its address. macOS does not
/// say where a download went once finished.
#[derive(Debug, Default)]
pub(crate) struct Downloads(Mutex<HashMap<Url, PathBuf>>);

/// What the page is told once the person answered the save dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
enum Saved {
    /// Kept there.
    Path { path: String },
    /// The person closed the dialog: nothing kept.
    Cancelled { cancelled: bool },
    /// The download or the move failed.
    Failed { failed: bool },
}

/// The name a download is saved under: the one the server gave, `Ipse.zip` otherwise.
fn name_of(suggested: &Path) -> String {
    suggested
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Ipse.zip".to_owned())
}

/// Answers a download of the window; returns whether it goes on.
pub(crate) fn handle<R: Runtime>(webview: &Webview<R>, event: DownloadEvent<'_>) -> bool {
    let app = webview.app_handle();
    match event {
        DownloadEvent::Requested { url, destination } => {
            let folder = std::env::temp_dir().join(format!("ipse-app-{}", std::process::id()));
            if std::fs::create_dir_all(&folder).is_err() {
                return false;
            }
            *destination = folder.join(name_of(destination));
            if let Some(downloads) = app.try_state::<Downloads>() {
                downloads
                    .0
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(url, destination.clone());
            }
            true
        }
        DownloadEvent::Finished { url, path, success } => {
            let written = app.try_state::<Downloads>().and_then(|downloads| {
                downloads
                    .0
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&url)
            });
            match path.or(written) {
                Some(path) if success => ask_where(app, path),
                other => {
                    if let Some(path) = other {
                        let _ = std::fs::remove_file(path);
                    }
                    tell(app, &Saved::Failed { failed: true });
                }
            }
            true
        }
        _ => true,
    }
}

/// Asks where to keep the file downloaded at `path`, then moves it there.
fn ask_where<R: Runtime>(app: &AppHandle<R>, path: PathBuf) {
    let name = name_of(&path);
    let mut dialog = app.dialog().file().set_file_name(&name);
    if Path::new(&name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        dialog = dialog.add_filter("Zip", &["zip"]);
    }
    if let Ok(documents) = app.path().document_dir() {
        dialog = dialog.set_directory(documents);
    }
    let told = app.clone();
    dialog.save_file(move |chosen| {
        let saved = match chosen.and_then(|c| c.into_path().ok()) {
            None => {
                let _ = std::fs::remove_file(&path);
                Saved::Cancelled { cancelled: true }
            }
            Some(to) => {
                if move_file(&path, &to).is_ok() {
                    Saved::Path {
                        path: to.to_string_lossy().into_owned(),
                    }
                } else {
                    let _ = std::fs::remove_file(&path);
                    Saved::Failed { failed: true }
                }
            }
        };
        tell(&told, &saved);
    });
}

/// Moves `from` to `to`, across disks too.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to)?;
    std::fs::remove_file(from)
}

/// Tells the page in the window what became of the download.
fn tell<R: Runtime>(app: &AppHandle<R>, saved: &Saved) {
    if let (Some(window), Ok(json)) = (app.get_webview_window("main"), serde_json::to_string(saved))
    {
        let _ = window.eval(script(&json));
    }
}

/// The script that hands `json` to the page.
fn script(json: &str) -> String {
    format!(
        "if (window.ipseApp) {{ window.ipseApp.saved = {json}; \
         window.dispatchEvent(new Event('ipse-app-saved')); }}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_keeps_the_servers_name() {
        assert_eq!(
            name_of(Path::new("/home/x/Downloads/Ipse 2026-11-29.zip")),
            "Ipse 2026-11-29.zip"
        );
        assert_eq!(name_of(Path::new("/")), "Ipse.zip");
    }

    #[test]
    fn the_page_is_told_where_it_went() {
        let json = serde_json::to_string(&Saved::Path {
            path: "/Users/ines/Ipse.zip".to_owned(),
        })
        .unwrap();
        assert_eq!(json, r#"{"path":"/Users/ines/Ipse.zip"}"#);
        assert_eq!(
            serde_json::to_string(&Saved::Cancelled { cancelled: true }).unwrap(),
            r#"{"cancelled":true}"#
        );
        let script = script(&json);
        assert!(
            script.contains("window.ipseApp.saved = {\"path\""),
            "{script}"
        );
        assert!(script.contains("ipse-app-saved"));
    }

    #[test]
    fn a_file_moves_where_the_person_chose() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("a.zip");
        std::fs::write(&from, "PK").unwrap();
        let to = dir.path().join("kept").join("b.zip");
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        move_file(&from, &to).unwrap();
        assert!(!from.exists());
        assert_eq!(std::fs::read(&to).unwrap(), b"PK");
    }
}
