//! What the first screen (`welcome/`) asks of the app.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Manager as _};

use crate::State;
use crate::memory::{self, New, Remembered, Taken};
use crate::remote::{self, Ask, BadAddress, Codes as _, Keychain, Remote};
use crate::server::{Failure, Server};
use crate::words::Words;

/// What the first screen shows.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(crate) enum Start {
    /// The memory is open: the window is on its way to it.
    Opened,
    /// A memory must be chosen or made.
    Choose(Choice),
}

/// The first screen's choices.
#[derive(Debug, Serialize)]
pub(crate) struct Choice {
    /// `fr` or `en`: the words of the screen.
    language: &'static str,
    /// Where a new memory would go.
    folder: PathBuf,
    /// Where the demo memory would go.
    demo_folder: PathBuf,
    /// The memory opened last, when it still exists.
    last: Option<PathBuf>,
    /// The address of the server opened last (issue #317).
    server: Option<String>,
    /// Its access code is kept: it reopens without asking for it.
    server_kept: bool,
    /// The problem is the server's: the screen opens its form at once.
    ask_server: bool,
    /// Why the last memory was not opened, if it was not.
    problem: Option<String>,
}

/// Opens the memory chosen last, unless `choose`; otherwise says what to choose from.
#[tauri::command]
pub(crate) async fn start(app: AppHandle, choose: bool) -> Start {
    let words = Words::here();
    let remembered = settings_dir(&app)
        .map(|dir| Remembered::read(&dir))
        .unwrap_or_default();
    let server = remembered
        .server
        .as_deref()
        .and_then(|text| remote::origin(text).ok());
    // The memory on a server closed on its own (its code refused): say why.
    let mut problem = app
        .state::<State>()
        .problem
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    let mut ask_server = problem.is_some();
    if !choose && problem.is_none() {
        if let Some(origin) = server.as_ref().filter(|_| remembered.on_server) {
            let reaching = origin.clone();
            let reopened = tauri::async_runtime::spawn_blocking(move || {
                remote::reopen(&Keychain, &reaching, remote::answers)
            })
            .await;
            match reopened {
                Ok(Ok(open)) => match open_remote(&app, open, &words) {
                    Ok(()) => return Start::Opened,
                    Err(said) => problem = Some(said),
                },
                Ok(Err(Ask::Code)) => problem = Some(words.code_needed.to_owned()),
                Ok(Err(Ask::Unreachable)) => problem = Some(words.unreachable.to_owned()),
                Err(_) => problem = Some(words.not_opened.to_owned()),
            }
            ask_server = true;
        } else if let Some(folder) = &remembered.folder {
            if memory::is_memory(folder) {
                match open_in_window(&app, folder.clone(), &words).await {
                    Ok(()) => return Start::Opened,
                    Err(said) => problem = Some(said),
                }
            } else {
                problem = Some(words.gone.to_owned());
            }
        }
    }
    let home = app.path().home_dir().unwrap_or_else(|_| PathBuf::from("."));
    let server_kept = server
        .as_ref()
        .is_some_and(|origin| Keychain.get(origin).is_some());
    Start::Choose(Choice {
        language: words.code,
        folder: memory::proposed(&home, false),
        demo_folder: memory::proposed(&home, true),
        last: remembered.folder.filter(|folder| memory::is_memory(folder)),
        server: server.map(|origin| shown(&origin)),
        server_kept,
        ask_server,
        problem,
    })
}

/// Makes a new memory, then opens it.
#[tauri::command]
pub(crate) async fn create(app: AppHandle, new: New) -> Result<(), String> {
    let words = Words::here();
    match memory::can_create(&new.folder) {
        Err(Taken::Memory) => return Err(words.memory_there.to_owned()),
        Err(Taken::NotEmpty) => return Err(words.not_empty.to_owned()),
        Ok(()) => {}
    }
    let folder = new.folder.clone();
    tauri::async_runtime::spawn_blocking(move || memory::create(&new))
        .await
        .map_err(|_| words.not_created.to_owned())?
        .map_err(|said| with_details(words.not_created, &said))?;
    open_in_window(&app, folder, &words).await
}

/// Opens the memory in `folder`.
#[tauri::command]
pub(crate) async fn open(app: AppHandle, folder: PathBuf) -> Result<(), String> {
    let words = Words::here();
    if !memory::is_memory(&folder) {
        return Err(words.no_memory_here.to_owned());
    }
    open_in_window(&app, folder, &words).await
}

/// Opens the memory served at `address` by `ipse serve` (issue #317), with `code`, the
/// interface's access code, kept in the system keychain; without `code`, with the one
/// kept for it.
#[tauri::command]
pub(crate) async fn open_server(
    app: AppHandle,
    address: String,
    code: Option<String>,
) -> Result<(), String> {
    let words = Words::here();
    let origin = remote::origin(&address).map_err(|bad| match bad {
        BadAddress::NotAnAddress => words.not_an_address.to_owned(),
        BadAddress::WithCredentials => words.with_credentials.to_owned(),
    })?;
    let typed = code
        .map(|code| code.trim().to_owned())
        .filter(|code| !code.is_empty());
    let reaching = origin.clone();
    let open = tauri::async_runtime::spawn_blocking(move || match typed {
        Some(code) => {
            if !remote::answers(&reaching) {
                return Err(Ask::Unreachable);
            }
            // Not kept (no keychain): it opens now, and is asked for at the next start.
            let _ = Keychain.set(&reaching, &code);
            Ok(Remote {
                origin: reaching,
                code,
            })
        }
        None => remote::reopen(&Keychain, &reaching, remote::answers),
    })
    .await
    .map_err(|_| words.not_opened.to_owned())?
    .map_err(|ask| match ask {
        Ask::Code => words.code_needed.to_owned(),
        Ask::Unreachable => words.unreachable.to_owned(),
    })?;
    if let Some(dir) = settings_dir(&app) {
        let mut remembered = Remembered::read(&dir);
        remembered.server = Some(origin.as_str().to_owned());
        remembered.on_server = true;
        // Not remembering only means choosing again at the next start.
        let _ = remembered.write(&dir);
    }
    open_remote(&app, open, &words)
}

/// The server refused the code kept for it: forgets it, closes the memory and goes
/// back to the first screen, which asks for the code again.
pub(crate) fn refused(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<State>();
        let open = state
            .remote
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let Some(open) = open else { return };
        remote::refused(&Keychain, &open.origin);
        state.stop();
        *state
            .problem
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some(Words::here().code_refused.to_owned());
        if let (Some(window), Some(url)) = (app.get_webview_window("main"), crate::welcome(true)) {
            let _ = window.navigate(url);
        }
    });
}

/// Takes the window to the memory on a server: its interface, which sends it to its
/// login page, where the app fills in the code ([`remote::log_in_script`]).
fn open_remote(app: &AppHandle, open: Remote, words: &Words) -> Result<(), String> {
    let state = app.state::<State>();
    state.stop();
    let url = open.origin.clone();
    *state
        .remote
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(open);
    // The server syncs the sources itself.
    crate::tray::local(app, false);
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| words.not_opened.to_owned())?;
    window
        .navigate(url)
        .map_err(|e| with_details(words.not_opened, &e.to_string()))
}

/// A server's address as the person reads it: `http://nas.local:7420`.
fn shown(origin: &tauri::Url) -> String {
    origin.as_str().trim_end_matches('/').to_owned()
}

/// Starts the server on `folder`, remembers the choice, and takes the window to it.
///
/// The app navigates the window itself: a page cannot, as the interface only accepts
/// its one-time address from the person (no other site may send them there), and a
/// navigation the app makes counts as theirs.
async fn open_in_window(app: &AppHandle, folder: PathBuf, words: &Words) -> Result<(), String> {
    let state = app.state::<State>();
    state.stop();
    let opened = folder.clone();
    let told = app.clone();
    let logs = app.path().app_log_dir().ok();
    let (server, address) = tauri::async_runtime::spawn_blocking(move || {
        Server::start(&opened, logs, move |event| {
            crate::prefs::notify(&told, &event);
        })
    })
    .await
    .map_err(|_| words.not_opened.to_owned())?
    .map_err(|failure| match failure {
        Failure::Missing => words.missing.to_owned(),
        Failure::Start(error) => with_details(words.not_opened, &error.to_string()),
        Failure::Said(said) => with_details(words.not_opened, &said),
    })?;
    *state
        .port
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(server.port);
    *state
        .server
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(server);
    crate::tray::local(app, true);
    if let Some(dir) = settings_dir(app) {
        let mut remembered = Remembered::read(&dir);
        remembered.folder = Some(folder);
        remembered.on_server = false;
        // Not remembering only means choosing again at the next start.
        let _ = remembered.write(&dir);
    }
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| words.not_opened.to_owned())?;
    let url = tauri::Url::parse(&address).map_err(|_| words.not_opened.to_owned())?;
    window
        .navigate(url)
        .map_err(|e| with_details(words.not_opened, &e.to_string()))
}

/// The app's settings folder.
fn settings_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok()
}

/// `message`, then what `ipse` said, when it said something.
fn with_details(message: &str, said: &str) -> String {
    if said.is_empty() {
        message.to_owned()
    } else {
        format!("{message}\n{said}")
    }
}
