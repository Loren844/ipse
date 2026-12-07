//! `ipse ui`: serves the interface on this computer and opens the browser on it
//! (decisions 0012 and 0013).
//!
//! The interface is written in Svelte, built into `ui/build/` and embedded in the
//! binary at compile time. The server around it only lets the person who ran the
//! command in:
//!
//! - It listens on `127.0.0.1` only, on a port the system picks at start.
//! - The browser is opened on `/login?code=…` with a one-time code, exchanged for a
//!   session cookie (`HttpOnly`, `SameSite=Strict`). Every other request without that
//!   cookie is refused, the interface's own files included.
//! - `Host` must name this computer and port, against DNS rebinding; `Origin` and
//!   `Sec-Fetch-Site`, when the browser sends them, must say the request comes from the
//!   interface itself, against other sites. A request that changes something must say
//!   so. `GET` never changes anything, but for exchanging the one-time code.
//! - The interface reads through the query layer with the owner's rights
//!   ([`Gateway::fresh_owner`]), and writes through the same paths as the command line.

use std::convert::Infallible;
use std::io::Write as _;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{self, HeaderMap, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use ipse_core::rights::Gateway;
use ipse_core::{Error, Result};
use serde::Serialize;

mod ais;
mod api;
mod around;
mod background;
mod edit;
mod encryption;
mod export;
pub(crate) mod guide;
mod history;
mod kinds;
mod map;
mod memory;
mod notes;
mod oauth;
mod questions;
mod review;
pub(crate) mod serve;
mod settings;
mod sources;
mod summaries;
mod timeline;

mod assets {
    include!(concat!(env!("OUT_DIR"), "/ui_assets.rs"));
}

type Body = BoxBody<Bytes, Infallible>;

/// Where the map's base map comes from, once the person accepted it (issues #135 and
/// #212, the threat model): its vector tiles and letters, only from there.
const MAP_TILES: &str = "https://tiles.openfreemap.org";
/// Where the Sources screen sends a file to import.
const UPLOAD: &str = "/api/sources/import";

/// The largest file imported from the interface: years of location history.
const MAX_UPLOAD: u64 = 2 * 1024 * 1024 * 1024;

/// The largest request body read.
const MAX_BODY: usize = 64 * 1024;

/// Who may use this server: the one-time code, then the sessions it opened.
struct Keys {
    /// BLAKE3 of the one-time code; `None` once it was used, and for `ipse serve`,
    /// which asks for the interface's access code instead.
    code: Option<blake3::Hash>,
    /// The sessions opened.
    sessions: Vec<Session>,
}

/// A session opened by a code.
struct Session {
    /// BLAKE3 of its cookie value.
    key: blake3::Hash,
    /// For `ipse serve`: the hash of the access code it was opened with, which must
    /// still be the interface's code.
    code: Option<blake3::Hash>,
    /// When it was opened.
    opened: std::time::Instant,
}

/// How long a session of `ipse serve` lasts (decision 0019).
const SESSION_DAYS: u64 = 30;

/// One server: the vault, who may use it, where it listens.
struct State {
    gateway: Mutex<Gateway>,
    /// Held while a source syncs: one sync at a time, from the scheduler or the
    /// person. The gateway is not held for the network part of a sync, so that the
    /// interface keeps answering; the vault's write lock keeps the writes apart.
    syncing: Mutex<()>,
    keys: Mutex<Keys>,
    port: u16,
    /// Serving the desktop app's window rather than a browser.
    app: bool,
    /// Wakes the background scheduler when the followed sources change; only for the
    /// desktop app and `ipse serve`.
    wake: Option<std::sync::mpsc::Sender<background::Wake>>,
    /// Served by `ipse serve` (decision 0019): the folder of the memory, where the
    /// interface's access code is kept.
    serving: Option<PathBuf>,
    /// The address `ipse serve` is reached at from the internet, when given
    /// (`--public-url`), for OAuth (issue #270).
    public_url: Option<String>,
    /// Approvals of AI apps waiting for their code to be exchanged (issue #270).
    grants: Mutex<Vec<oauth::Grant>>,
    /// A new key whose recovery phrase is shown, until three of its words come back
    /// (decision 0021).
    pending_key: Mutex<Option<ipse_core::seal::Key>>,
    /// The memory's `.zip`, written and not downloaded yet (issue #267).
    export: Mutex<Option<export::Pending>>,
}

/// How `ipse ui` hands the interface over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Start {
    /// Opens the browser on the interface.
    Browser,
    /// Prints the one-time address for the person to open.
    Print,
    /// Started by the desktop app: prints the one-time address alone on one line, for
    /// the app to open in its window, and stops when the app closes this command's
    /// input (the app quit or crashed), so that the server never outlives it.
    App,
}

/// Serves the interface of the memory in `vault` (the current folder by default) and
/// hands it over as `start` says.
///
/// # Errors
///
/// Errors of [`Gateway::open`]; [`Error::Io`] when no port can be listened on.
pub(crate) fn run(vault: Option<PathBuf>, start: Start) -> Result<()> {
    let gateway = Gateway::open(&vault.unwrap_or_else(|| PathBuf::from(".")))?;
    let preferred = if start == Start::App {
        app_ports(gateway.vault().root())
    } else {
        Vec::new()
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| Error::Refused(format!("Ipse could not start: {e}")))?;
    runtime.block_on(async move {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
        let mut chosen = None;
        for port in preferred {
            if let Ok(listener) = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
                chosen = Some(listener);
                break;
            }
        }
        let listener = match chosen {
            Some(listener) => Ok(listener),
            None => tokio::net::TcpListener::bind(address).await,
        }
        .map_err(|source| Error::Io {
            action: "listen on",
            path: PathBuf::from(address.to_string()),
            source,
        })?;
        let port = listener
            .local_addr()
            .map_err(|e| Error::Refused(format!("Ipse could not start: {e}")))?
            .port();
        let code = random()?;
        let (wake, wakes) = std::sync::mpsc::channel();
        let state = Arc::new(State {
            gateway: Mutex::new(gateway),
            syncing: Mutex::new(()),
            keys: Mutex::new(Keys {
                code: Some(blake3::hash(code.as_bytes())),
                sessions: Vec::new(),
            }),
            port,
            app: start == Start::App,
            wake: (start == Start::App).then(|| wake.clone()),
            serving: None,
            public_url: None,
            grants: Mutex::new(Vec::new()),
            pending_key: Mutex::new(None),
            export: Mutex::new(None),
        });
        let login = format!("http://127.0.0.1:{port}/login?code={code}");
        // Written without panicking: the terminal may be gone while the server runs on.
        let mut out = std::io::stdout();
        if start == Start::App {
            let _ = writeln!(out, "{login}");
            let _ = out.flush();
            background::start(&state, wakes);
            stop_with_the_app(wake);
        } else {
            let said = if start == Start::Browser && open_browser(&login) {
                format!("Ipse is open in your browser, at http://127.0.0.1:{port}/.")
            } else {
                format!("Open this address in your browser (it works once): {login}")
            };
            let _ = writeln!(out, "{said}");
            let _ = writeln!(
                out,
                "Keep this window open while you use Ipse; Ctrl+C closes it."
            );
            let _ = out.flush();
        }

        accept(listener, state, None).await
    })
}

/// Answers every connection to `listener`, for ever; `/mcp` goes to `mcp` when given
/// (`ipse serve`).
async fn accept(
    listener: tokio::net::TcpListener,
    state: Arc<State>,
    mcp: Option<serve::Mcp>,
) -> Result<()> {
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            continue;
        };
        let state = Arc::clone(&state);
        let mcp = mcp.clone();
        tokio::spawn(async move {
            let service = hyper::service::service_fn(move |request: Request<Incoming>| {
                let state = Arc::clone(&state);
                let mcp = mcp.clone();
                async move {
                    if let Some(mcp) = mcp
                        && request.uri().path() == crate::mcp::http::PATH
                    {
                        // Where an app finds how to be approved (issue #270).
                        let metadata = oauth::base(request.headers(), state.public_url.as_deref())
                            .map(|base| oauth::resource_metadata(&base));
                        return crate::mcp::http::answer(
                            request,
                            mcp.service,
                            mcp.gateway,
                            metadata.as_deref(),
                        )
                        .await;
                    }
                    let (parts, body) = request.into_parts();
                    // OAuth's discovery, registration and token, for any app: no
                    // session, no browser (issue #270).
                    if state.serving.is_some() && oauth::is_open(parts.uri.path()) {
                        let answer = match Limited::new(body, MAX_BODY).collect().await {
                            Ok(body) => {
                                let request = Request::from_parts(parts, body.to_bytes());
                                let state = Arc::clone(&state);
                                tokio::task::spawn_blocking(move || {
                                    oauth::open_answer(&request, &state)
                                })
                                .await
                                .unwrap_or_else(|_| refused(StatusCode::INTERNAL_SERVER_ERROR))
                            }
                            Err(_) => refused(StatusCode::PAYLOAD_TOO_LARGE),
                        };
                        return Ok::<_, Infallible>(secured(answer));
                    }
                    // A file to import is written to disk as it arrives.
                    if parts.method == Method::POST && parts.uri.path() == UPLOAD {
                        return Ok::<_, Infallible>(secured(upload(&parts, body, &state).await));
                    }
                    let logging_in = parts.method == Method::POST && parts.uri.path() == "/login";
                    // Any other body is read whole, up to a size no form of the
                    // interface comes near.
                    let answer = match Limited::new(body, MAX_BODY).collect().await {
                        // Off the server's thread: an answer can wait on the memory or
                        // on a source, and the other requests go on meanwhile.
                        Ok(body) => {
                            let request = Request::from_parts(parts, body.to_bytes());
                            let state = Arc::clone(&state);
                            tokio::task::spawn_blocking(move || answer(&request, &state))
                                .await
                                .unwrap_or_else(|_| refused(StatusCode::INTERNAL_SERVER_ERROR))
                        }
                        Err(_) => refused(StatusCode::PAYLOAD_TOO_LARGE),
                    };
                    if logging_in && answer.status() == StatusCode::UNAUTHORIZED {
                        // A wrong access code waits before its answer.
                        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    }
                    Ok::<_, Infallible>(secured(answer))
                }
            });
            let _ = hyper::server::conn::http1::Builder::new()
                .serve_connection(TokioIo::new(stream), service)
                .await;
        });
    }
}

/// The ports the desktop app's server tries, in order, for the memory in `root`: always
/// the same ones for a memory, so that what the window keeps for a site (the theme, the
/// interface's language) is still there at the next start. Several, because a port can be
/// taken, or reserved by the system (Windows sets aside ranges of the dynamic ports);
/// any free port when none of them is. The first is the one earlier versions used.
fn app_ports(root: &std::path::Path) -> Vec<u16> {
    let hash = blake3::hash(root.as_os_str().as_encoded_bytes());
    hash.as_bytes()
        .chunks_exact(2)
        .take(8)
        // The dynamic range, 49152 to 65535.
        .map(|pair| 49152 + u16::from_le_bytes([pair[0], pair[1]]) % 16384)
        .collect()
}

/// Reads the desktop app's requests on the input, one per line: `sync` syncs every
/// followed source now. Ends the process once the input reaches its end: the app
/// holds it open while it runs, and the system closes it when the app quits or
/// crashes.
fn stop_with_the_app(wake: std::sync::mpsc::Sender<background::Wake>) {
    std::thread::spawn(move || {
        let mut line = String::new();
        let mut input = std::io::stdin().lock();
        while std::io::BufRead::read_line(&mut input, &mut line).is_ok_and(|n| n > 0) {
            if line.trim() == "sync" {
                let _ = wake.send(background::Wake::Now);
            }
            line.clear();
        }
        std::process::exit(0);
    });
}

/// 32 random bytes, in hex.
fn random() -> Result<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| Error::Refused("This computer could not make a random code.".to_owned()))?;
    Ok(blake3::Hash::from_bytes(bytes).to_hex().to_string())
}

/// Opens `url` in the person's browser. Returns whether it could.
pub(crate) fn open_browser(url: &str) -> bool {
    let mut command = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        let mut command = std::process::Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        std::process::Command::new("xdg-open")
    };
    command
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_ok()
}

/// One request: where it comes from, who sends it, then what it asks.
fn answer(request: &Request<Bytes>, state: &State) -> Response<Body> {
    let headers = request.headers();
    // An app sends the person to approve it from its own site (issue #270): the page
    // is shown, never framed; approving is a form of this page, checked as any change.
    if state.serving.is_some()
        && request.uri().path() == oauth::AUTHORIZE
        && request.method() == Method::GET
    {
        return if has_session(headers, state) {
            oauth::authorize(request, state)
        } else {
            oauth::without_session(request)
        };
    }
    if let Some(refusal) = where_from(request.method(), headers, state) {
        return refused(refusal);
    }
    let path = request.uri().path();
    if path == "/login" {
        return if state.serving.is_some() {
            serve::login(request, state)
        } else {
            login(request, state)
        };
    }
    // What a phone fetches to put Ipse on its home screen, often without the session
    // (issue #402): the icons and the manifest, nothing of the memory. Only on a
    // server: `ipse ui` on this computer opens nothing without its session.
    if state.serving.is_some()
        && PUBLIC_FILES.contains(&path)
        && (request.method() == Method::GET || request.method() == Method::HEAD)
    {
        return asset(path);
    }
    if !has_session(headers, state) {
        return if path.starts_with("/api/") {
            json_error(StatusCode::UNAUTHORIZED, "This session has ended.")
        } else if state.serving.is_some() {
            serve::to_login()
        } else {
            closed_page(state.app)
        };
    }
    if let Some(api) = path.strip_prefix("/api/") {
        return api_answer(request, api, state);
    }
    if state.serving.is_some() && path == oauth::AUTHORIZE {
        return oauth::authorize(request, state);
    }
    if request.method() != Method::GET && request.method() != Method::HEAD {
        return refused(StatusCode::METHOD_NOT_ALLOWED);
    }
    asset(path)
}

/// A file to import from the Sources screen: the same checks as any request, then
/// the body is written as it arrives to the system's temporary folder, imported, and
/// removed. The file's name comes in the query (`?name=contacts.vcf`): its extension
/// says what it holds.
async fn upload(
    parts: &hyper::http::request::Parts,
    mut body: Incoming,
    state: &State,
) -> Response<Body> {
    let headers = &parts.headers;
    if let Some(refusal) = where_from(&parts.method, headers, state) {
        return refused(refusal);
    }
    if !has_session(headers, state) {
        return json_error(StatusCode::UNAUTHORIZED, "This session has ended.");
    }
    let query = parts.uri.query().unwrap_or_default();
    let name = parameter(query, "name").unwrap_or_default();
    let connector = parameter(query, "connector").filter(|c| !c.is_empty());
    let Ok(random) = random() else {
        return refused(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let path = sources::upload_path(&random[..16], &name);
    let written = async {
        let mut file = tokio::fs::File::create(&path).await?;
        let mut size: u64 = 0;
        while let Some(frame) = body.frame().await {
            let frame = frame.map_err(std::io::Error::other)?;
            if let Ok(data) = frame.into_data() {
                size += data.len() as u64;
                if size > MAX_UPLOAD {
                    return Err(std::io::Error::other("too large"));
                }
                tokio::io::AsyncWriteExt::write_all(&mut file, &data).await?;
            }
        }
        tokio::io::AsyncWriteExt::flush(&mut file).await
    }
    .await;
    if written.is_err() {
        let _ = std::fs::remove_file(&path);
        return refused(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let mut gateway = state.gateway.lock().unwrap_or_else(PoisonError::into_inner);
    match sources::import(&mut gateway, &path, &name, connector.as_deref()) {
        Ok(change) => json(StatusCode::OK, &change),
        Err(error) => {
            // The details name files of the vault: they stay in this terminal.
            eprintln!("{error}");
            json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Ipse could not read or write the memory folder. The terminal says why.",
            )
        }
    }
}

/// Why a request is refused for where it comes from, if it is: a `Host` that is not
/// this computer, or a page that is not the interface's. `ipse serve` takes any
/// `Host`, and the interface's pages are those of the address the request names.
fn where_from(method: &Method, headers: &HeaderMap, state: &State) -> Option<StatusCode> {
    if state.serving.is_some() {
        return (!serve::from_its_pages(method, headers)).then_some(StatusCode::FORBIDDEN);
    }
    if !host_is_here(headers, state.port) {
        return Some(StatusCode::MISDIRECTED_REQUEST);
    }
    (!from_the_interface(method, headers, state.port)).then_some(StatusCode::FORBIDDEN)
}

/// `Host` is this computer, at this port.
fn host_is_here(headers: &HeaderMap, port: u16) -> bool {
    let Some(host) = headers.get(header::HOST).and_then(|h| h.to_str().ok()) else {
        return false;
    };
    host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
}

/// The request comes from the interface's own pages, or from the person opening it: a
/// browser's `Origin` and `Sec-Fetch-Site` say so when they are sent. A request that
/// changes something must send an `Origin` of this server.
fn from_the_interface(method: &Method, headers: &HeaderMap, port: u16) -> bool {
    same_origin(method, headers, |o| {
        o == format!("http://127.0.0.1:{port}") || o == format!("http://localhost:{port}")
    })
}

/// The request comes from a page whose origin is `ours`, or from the person opening
/// it; a request that changes something sends its `Origin`.
fn same_origin(method: &Method, headers: &HeaderMap, ours: impl Fn(&str) -> bool) -> bool {
    let origin = headers.get(header::ORIGIN).and_then(|h| h.to_str().ok());
    if origin.is_some_and(|o| !ours(o)) {
        return false;
    }
    let site = headers.get("sec-fetch-site").and_then(|h| h.to_str().ok());
    if site.is_some_and(|s| s != "same-origin" && s != "none") {
        return false;
    }
    let reads = *method == Method::GET || *method == Method::HEAD;
    reads || origin.is_some()
}

/// Exchanges the one-time code for a session cookie, once.
fn login(request: &Request<Bytes>, state: &State) -> Response<Body> {
    if request.method() != Method::GET {
        return refused(StatusCode::METHOD_NOT_ALLOWED);
    }
    let code = request
        .uri()
        .query()
        .unwrap_or_default()
        .split('&')
        .find_map(|pair| pair.strip_prefix("code="))
        .unwrap_or_default();
    let mut keys = state.keys.lock().unwrap_or_else(PoisonError::into_inner);
    // `blake3::Hash` compares in constant time.
    let valid = keys
        .code
        .is_some_and(|expected| !code.is_empty() && blake3::hash(code.as_bytes()) == expected);
    if !valid {
        return closed_page(state.app);
    }
    let Ok(session) = random() else {
        return refused(StatusCode::INTERNAL_SERVER_ERROR);
    };
    keys.code = None;
    keys.sessions.push(Session {
        key: blake3::hash(session.as_bytes()),
        code: None,
        opened: std::time::Instant::now(),
    });
    let mut response = if state.app {
        // The app's window comes here from the app's own page, another site for the
        // webview, which would then hold back a `SameSite=Strict` cookie on a redirect.
        // The page goes on to the interface itself, from this site.
        const PAGE: &str = "<!doctype html><html><head><meta charset=\"utf-8\">\
<meta http-equiv=\"refresh\" content=\"0;url=/\"><title>Ipse</title></head><body></body></html>";
        let mut response = Response::new(Full::new(Bytes::from_static(PAGE.as_bytes())).boxed());
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
        response
    } else {
        let mut response = Response::new(empty_body());
        *response.status_mut() = StatusCode::SEE_OTHER;
        response
            .headers_mut()
            .insert(header::LOCATION, HeaderValue::from_static("/"));
        response
    };
    let headers = response.headers_mut();
    if let Ok(cookie) = HeaderValue::from_str(&format!(
        "{}={session}; HttpOnly; SameSite=Strict; Path=/",
        cookie_name(state.port)
    )) {
        headers.insert(header::SET_COOKIE, cookie);
    }
    response
}

/// The cookie's name: one per server, as browsers share cookies between the ports of
/// one computer.
fn cookie_name(port: u16) -> String {
    format!("ipse_{port}")
}

/// The request carries the cookie of a session this server opened.
fn has_session(headers: &HeaderMap, state: &State) -> bool {
    let name = cookie_name(state.port);
    // `ipse serve`: the access code the session was opened with must still be the
    // interface's, and the session young enough.
    let code = state.serving.as_deref().map(crate::cmd::access::current);
    let lasts = std::time::Duration::from_hours(24 * SESSION_DAYS);
    let keys = state.keys.lock().unwrap_or_else(PoisonError::into_inner);
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|h| h.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter(|(key, _)| *key == name)
        .any(|(_, value)| {
            let presented = blake3::hash(value.as_bytes());
            // `blake3::Hash` compares in constant time.
            keys.sessions.iter().any(|session| {
                session.key == presented
                    && code.is_none_or(|code| code.is_some() && code == session.code)
                    && (session.code.is_none() || session.opened.elapsed() < lasts)
            })
        })
}

/// A change asked by the interface: a `POST` of JSON, already checked; `served`, by
/// `ipse serve`, on a machine that may not be the person's.
fn change(gateway: &mut Gateway, path: &str, body: &[u8], served: bool) -> Result<Option<Vec<u8>>> {
    if path.starts_with("proposals/") {
        review::decide(gateway, path, body).map(|v| v.map(|v| to_json(&v)))
    } else if path == "settings" {
        settings::change(gateway, body).map(|v| Some(to_json(&v)))
    } else if path == "notes" {
        notes::add(gateway, body).map(|v| Some(to_json(&v)))
    } else if path == "guide" {
        guide::change(gateway, body).map(|v| Some(to_json(&v)))
    } else if path == "guide/about" {
        guide::about(gateway, body).map(|v| Some(to_json(&v)))
    } else if let Some(action) = path.strip_prefix("sources/community/") {
        sources::community(gateway, action, body, served)
    } else if let Some(action) = path.strip_prefix("sources/") {
        sources::change(gateway, action, body).map(|v| v.map(|v| to_json(&v)))
    } else if path == "files" || path == "files/copies" || path.starts_with("file/") {
        edit::change(gateway, path, body)
    } else if path.starts_with("questions/") {
        questions::decide(gateway, path, body).map(|v| v.map(|v| to_json(&v)))
    } else if path.starts_with("summaries/") {
        summaries::correct(gateway, path, body).map(|v| v.map(|v| to_json(&v)))
    } else if let Some(id) = path
        .strip_prefix("history/")
        .and_then(|rest| rest.strip_suffix("/undo"))
    {
        history::undo(gateway, id).map(|v| Some(to_json(&v)))
    } else {
        ais::change(gateway, path, body, served)
    }
}

/// A read of the JSON API: a `GET`, with the owner's rights.
fn read(gateway: &mut Gateway, path: &str, query: &str, served: bool) -> Result<Option<Vec<u8>>> {
    let param = |name: &str| parameter(query, name);
    match path {
        "app" => api::app(gateway, served).map(|v| Some(to_json(&v))),
        "home" => api::home(gateway).map(|v| Some(to_json(&v))),
        "people" => {
            let offset = param("offset").and_then(|o| o.parse().ok()).unwrap_or(0);
            api::people(gateway, param("q").as_deref(), offset).map(|v| Some(to_json(&v)))
        }
        "events" => api::events(gateway, param("from").as_deref(), param("to").as_deref())
            .map(|v| Some(to_json(&v))),
        "proposals" => review::list(gateway).map(|v| Some(to_json(&v))),
        "ais" => ais::view(gateway).map(|v| Some(to_json(&v))),
        "history" => {
            let offset = param("offset").and_then(|o| o.parse().ok()).unwrap_or(0);
            history::changes(gateway, offset).map(|v| Some(to_json(&v)))
        }
        "questions" => questions::list(gateway).map(|v| Some(to_json(&v))),
        "settings" => Ok(Some(to_json(&settings::view(gateway)))),
        "disk" => Ok(Some(to_json(&settings::disk(gateway)))),
        "map" => map::view(gateway).map(|v| Some(to_json(&v))),
        "timeline" => {
            let work = param("work").is_some_and(|w| w == "1");
            timeline::view(gateway, param("person").as_deref(), work).map(|v| Some(to_json(&v)))
        }
        "sources" => sources::view(gateway).map(|v| Some(to_json(&v))),
        "memory" => memory::overview(gateway).map(|v| Some(to_json(&v))),
        "search" => {
            let few = param("few").is_some_and(|f| f == "1");
            memory::search(gateway, param("q").as_deref(), few).map(|v| Some(to_json(&v)))
        }
        "around" => {
            let offset = param("offset").and_then(|o| o.parse().ok()).unwrap_or(0);
            around::view(
                gateway,
                param("id").as_deref(),
                param("section").as_deref(),
                offset,
            )
            .map(|v| v.map(|v| to_json(&v)))
        }
        "accesses" => history::accesses(gateway).map(|v| Some(to_json(&v))),
        "runs" => history::runs_view(gateway).map(|v| Some(to_json(&v))),
        "summaries" => {
            let offset = param("offset").and_then(|o| o.parse().ok()).unwrap_or(0);
            summaries::page(
                gateway,
                param("period").as_deref(),
                offset,
                param("before").as_deref(),
            )
            .map(|v| Some(to_json(&v)))
        }
        _ => {
            if let Some(folder) = path.strip_prefix("memory/") {
                let offset = param("offset").and_then(|o| o.parse().ok()).unwrap_or(0);
                memory::list(gateway, folder, param("q").as_deref(), offset)
                    .map(|v| v.map(|v| to_json(&v)))
            } else if let Some(id) = path
                .strip_prefix("file/")
                .and_then(|rest| rest.strip_suffix("/edit"))
            {
                edit::view(gateway, id).map(|v| v.map(|v| to_json(&v)))
            } else if let Some(id) = path
                .strip_prefix("file/")
                .and_then(|rest| rest.strip_suffix("/text"))
            {
                edit::text(gateway, id).map(|v| v.map(|v| to_json(&v)))
            } else if let Some(id) = path.strip_prefix("file/") {
                api::file(gateway, id).map(|v| v.map(|v| to_json(&v)))
            } else if let Some(day) = path.strip_prefix("notes/") {
                notes::day(gateway, day).map(|v| v.map(|v| to_json(&v)))
            } else if let Some(kind) = path.strip_prefix("kinds/") {
                kinds::view(gateway, kind).map(|v| v.map(|v| to_json(&v)))
            } else if let Some(id) = path.strip_prefix("proposals/") {
                review::one(gateway, id).map(|v| v.map(|v| to_json(&v)))
            } else if let Some(instance) = path
                .strip_prefix("runs/")
                .and_then(|rest| rest.strip_suffix("/diagnostics"))
            {
                history::diagnostics_view(gateway, instance).map(|v| v.map(|v| to_json(&v)))
            } else {
                Ok(None)
            }
        }
    }
}

/// The JSON API, every answer read or written with the owner's rights. Reads are
/// `GET`; a change is a `POST` of JSON from the interface's own page.
fn api_answer(request: &Request<Bytes>, path: &str, state: &State) -> Response<Body> {
    let method = request.method();
    let query = request.uri().query().unwrap_or_default();
    if method == Method::GET && export::is_download(path) {
        return export::download(path, state).unwrap_or_else(|| {
            json_error(StatusCode::NOT_FOUND, "This export was already downloaded.")
        });
    }
    let answer = if method == Method::POST && path == "export" {
        if !json_request(request) {
            return refused(StatusCode::UNSUPPORTED_MEDIA_TYPE);
        }
        export::prepare(state).map(|v| Some(to_json(&v)))
    } else if method == Method::POST
        && (path == "sources/sign-in" || path == "sources/sign-in-status")
    {
        // Not under the gateway: the sign-in waits on the person, in the background.
        if !json_request(request) {
            return refused(StatusCode::UNSUPPORTED_MEDIA_TYPE);
        }
        let change = if path == "sources/sign-in" {
            sources::sign_in(state, request.body())
        } else {
            sources::sign_in_status(state, request.body())
        };
        change.map(|v| Some(to_json(&v)))
    } else if method == Method::POST && path == "sources/sync" {
        // Not under the gateway: the sync waits on the network, and the interface
        // keeps answering meanwhile.
        if !json_request(request) {
            return refused(StatusCode::UNSUPPORTED_MEDIA_TYPE);
        }
        let synced = sources::sync_now(state, request.body()).map(|v| Some(to_json(&v)));
        if synced.is_ok()
            && let Some(wake) = &state.wake
        {
            let _ = wake.send(background::Wake::Changed);
        }
        synced
    } else {
        let mut gateway = state.gateway.lock().unwrap_or_else(PoisonError::into_inner);
        let gateway = &mut *gateway;
        if method == Method::POST
            && let Some(action) = path.strip_prefix("encryption/")
        {
            if !json_request(request) {
                return refused(StatusCode::UNSUPPORTED_MEDIA_TYPE);
            }
            encryption::change(gateway, &state.pending_key, action, request.body())
        } else if method == Method::GET {
            read(gateway, path, query, state.serving.is_some())
        } else if method == Method::POST
            && (path.starts_with("proposals/")
                || path == "ais"
                || path.starts_with("ais/")
                || path == "categories"
                || path.starts_with("history/")
                || path.starts_with("summaries/")
                || path.starts_with("questions/")
                || path == "files"
                || path == "files/copies"
                || path.starts_with("file/")
                || path == "settings"
                || path == "guide"
                || path == "guide/about"
                || path == "notes"
                || path.starts_with("sources/"))
        {
            if !json_request(request) {
                return refused(StatusCode::UNSUPPORTED_MEDIA_TYPE);
            }
            let changed = change(gateway, path, request.body(), state.serving.is_some());
            if path.starts_with("sources/")
                && changed.is_ok()
                && let Some(wake) = &state.wake
            {
                // A source followed or no longer followed: the scheduler plans again.
                let _ = wake.send(background::Wake::Changed);
            }
            changed
        } else {
            return refused(StatusCode::METHOD_NOT_ALLOWED);
        }
    };
    match answer {
        Ok(Some(body)) => json_body(StatusCode::OK, body),
        Ok(None) => json_error(StatusCode::NOT_FOUND, "There is nothing at this address."),
        // A change that no longer fits (already decided, stale) conflicts with the
        // memory as it is; a read asked wrongly is a bad request.
        Err(Error::Refused(message)) if method == Method::POST => {
            json_error(StatusCode::CONFLICT, &message)
        }
        Err(Error::Refused(message)) => json_error(StatusCode::BAD_REQUEST, &message),
        Err(error) => {
            // The details name files of the vault: they stay in this terminal.
            eprintln!("{error}");
            json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Ipse could not read or write the memory folder. The terminal says why.",
            )
        }
    }
}

/// The request says it carries JSON, as the interface's own page sends it.
fn json_request(request: &Request<Bytes>) -> bool {
    request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .is_some_and(|t| t.split(';').next() == Some("application/json"))
}

/// The value of `name` in a query string, percent-decoded (`+` is a space).
pub(crate) fn parameter(query: &str, name: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| decode(value))
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(byte) => {
                        out.push(byte);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn to_json(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_default()
}

/// The interface's files served without a session (issue #402): its icons and its web
/// app manifest, which hold nothing of the memory.
const PUBLIC_FILES: [&str; 6] = [
    "/favicon.svg",
    "/apple-touch-icon.png",
    "/icon-192.png",
    "/icon-512.png",
    "/icon-maskable-512.png",
    "/manifest.webmanifest",
];

/// A file of the interface; any other page is the interface's own `index.html`, which
/// shows the right screen.
fn asset(path: &str) -> Response<Body> {
    let rel = path.trim_start_matches('/');
    let found = assets::ASSETS.iter().find(|(name, _, _)| *name == rel);
    let (name, content, media) = match found {
        Some(file) => *file,
        None if rel.starts_with("_app/") || rel.contains('.') => {
            return refused(StatusCode::NOT_FOUND);
        }
        None => match assets::ASSETS
            .iter()
            .find(|(name, _, _)| *name == "index.html")
        {
            Some(file) => *file,
            None => return refused(StatusCode::NOT_FOUND),
        },
    };
    let mut response = Response::new(Full::new(Bytes::from_static(content)).boxed());
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(media));
    let cache = if name.starts_with("_app/immutable/") {
        "private, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    response
}

/// The page shown without a session: how to open Ipse, in both languages.
fn closed_page(app: bool) -> Response<Body> {
    const PAGE: &str = "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Ipse</title></head>\
<body><main><h1>Ipse</h1><p>Pour ouvrir votre mémoire, lancez <code>ipse ui</code> sur cet ordinateur.</p>\
<p lang=\"en\">To open your memory, run <code>ipse ui</code> on this computer.</p></main></body></html>";
    const IN_THE_APP: &str = "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Ipse</title></head>\
<body><main><h1>Ipse</h1><p>Cette session est terminée : quittez Ipse et rouvrez-le.</p>\
<p lang=\"en\">This session has ended: quit Ipse and open it again.</p></main></body></html>";
    let page = if app { IN_THE_APP } else { PAGE };
    let mut response = Response::new(Full::new(Bytes::from_static(page.as_bytes())).boxed());
    *response.status_mut() = StatusCode::FORBIDDEN;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    response
}

fn json(status: StatusCode, value: &impl Serialize) -> Response<Body> {
    json_body(status, to_json(value))
}

fn json_body(status: StatusCode, body: Vec<u8>) -> Response<Body> {
    let mut response = Response::new(Full::new(Bytes::from(body)).boxed());
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn json_error(status: StatusCode, message: &str) -> Response<Body> {
    json(status, &serde_json::json!({ "error": message }))
}

fn refused(status: StatusCode) -> Response<Body> {
    let mut response = Response::new(empty_body());
    *response.status_mut() = status;
    response
}

fn empty_body() -> Body {
    Full::new(Bytes::new()).boxed()
}

/// Headers every answer carries: what the page may load (nothing from the network),
/// and that it may not be framed or sniffed.
fn secured(mut response: Response<Body>) -> Response<Body> {
    let policy = format!(
        "default-src 'self'; script-src {}; style-src 'self' 'unsafe-inline'; img-src 'self' data: {MAP_TILES}; \
         font-src 'self'; connect-src 'self' {MAP_TILES}; object-src 'none'; base-uri 'none'; \
         form-action 'self'; frame-ancestors 'none'",
        assets::SCRIPT_SRC
    );
    let headers = response.headers_mut();
    // A page with a policy of its own (OAuth's approval) keeps it.
    if let Ok(policy) = HeaderValue::from_str(&policy)
        && !headers.contains_key(header::CONTENT_SECURITY_POLICY)
    {
        headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    for (name, value) in [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_FRAME_OPTIONS, "DENY"),
    ] {
        // A page with a form keeps its own referrer policy (`same-origin`): under
        // `no-referrer`, a browser sends `Origin: null` with the form, refused.
        if !headers.contains_key(&name) {
            headers.insert(name, HeaderValue::from_static(value));
        }
    }
    headers.insert(
        "cross-origin-opener-policy",
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(
                header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        map
    }

    #[test]
    fn a_memory_always_tries_the_same_ports() {
        let root = std::path::Path::new("/home/ines/Ipse");
        let ports = app_ports(root);
        assert_eq!(ports, app_ports(root));
        assert_eq!(ports.len(), 8);
        assert!(ports.iter().all(|p| *p >= 49152));
        assert_ne!(ports, app_ports(std::path::Path::new("/home/ines/Other")));
    }

    #[test]
    fn only_this_computer_and_port() {
        assert!(host_is_here(&headers(&[("host", "127.0.0.1:5000")]), 5000));
        assert!(host_is_here(&headers(&[("host", "localhost:5000")]), 5000));
        for host in [
            "127.0.0.1:5001",
            "evil.example:5000",
            "127.0.0.1",
            "0.0.0.0:5000",
        ] {
            assert!(!host_is_here(&headers(&[("host", host)]), 5000), "{host}");
        }
        assert!(!host_is_here(&HeaderMap::new(), 5000));
    }

    #[test]
    fn only_requests_from_the_interface() {
        let get = Method::GET;
        let post = Method::POST;
        assert!(from_the_interface(&get, &HeaderMap::new(), 5000));
        assert!(from_the_interface(
            &get,
            &headers(&[("sec-fetch-site", "none")]),
            5000
        ));
        assert!(from_the_interface(
            &post,
            &headers(&[
                ("origin", "http://127.0.0.1:5000"),
                ("sec-fetch-site", "same-origin")
            ]),
            5000
        ));
        for refused in [
            headers(&[("origin", "https://evil.example")]),
            headers(&[("origin", "http://127.0.0.1:3000")]),
            headers(&[("sec-fetch-site", "cross-site")]),
            headers(&[("sec-fetch-site", "same-site")]),
        ] {
            assert!(!from_the_interface(&get, &refused, 5000), "{refused:?}");
        }
        assert!(
            !from_the_interface(&post, &HeaderMap::new(), 5000),
            "a change says where it comes from"
        );
    }

    #[test]
    fn query_parameters_are_decoded() {
        assert_eq!(
            parameter("q=%C3%A9lodie+m&offset=10", "q").as_deref(),
            Some("élodie m")
        );
        assert_eq!(
            parameter("q=%C3%A9lodie+m&offset=10", "offset").as_deref(),
            Some("10")
        );
        assert_eq!(parameter("q=50%", "q").as_deref(), Some("50%"));
        assert_eq!(parameter("q=%zz", "q").as_deref(), Some("%zz"));
        assert_eq!(parameter("", "q"), None);
    }

    #[test]
    fn the_interface_is_embedded_with_its_script_hash() {
        assert!(
            assets::ASSETS
                .iter()
                .any(|(name, _, _)| *name == "index.html")
        );
        assert!(
            assets::SCRIPT_SRC.starts_with("'self' 'sha256-"),
            "{}",
            assets::SCRIPT_SRC
        );
    }
}
