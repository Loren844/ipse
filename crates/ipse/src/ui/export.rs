//! Settings → Your memory → Export as .zip (issue #267). `POST /api/export` writes the
//! memory's `.zip` (as `ipse export`) to the system's temporary folder and answers with
//! its name, its size, the sources whose secret stays behind, and a one-time address;
//! `GET /api/export/<token>` sends it as a download, read as it goes, then removes it.
//! The browser, or the desktop app's save dialog, puts it where the person chooses.

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::PoisonError;
use std::task::{Context, Poll};

use http_body_util::BodyExt as _;
use hyper::body::{Body as HttpBody, Bytes, Frame};
use hyper::header::{self, HeaderValue};
use hyper::{Response, StatusCode};
use ipse_core::Result;
use serde::Serialize;
use tokio::io::{AsyncRead, ReadBuf};

use super::{Body, State};
use crate::cmd::export;

/// The address the `.zip` is downloaded from, followed by its one-time token.
const DOWNLOAD: &str = "export/";

/// How much of the `.zip` is read at a time while it is sent.
const CHUNK: usize = 64 * 1024;

/// An export written and not downloaded yet. Its file is removed when it is dropped:
/// sent, replaced by a newer export, or the server stopped.
#[derive(Debug)]
pub(super) struct Pending {
    token: String,
    path: PathBuf,
    name: String,
}

impl Drop for Pending {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// What the interface shows once the `.zip` is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../../ui/src/lib/types/")
)]
pub(crate) struct ExportView {
    /// The file's name, as it is saved: `Ipse 2026-11-29.zip`.
    file: String,
    /// Its size, in bytes.
    #[cfg_attr(test, ts(type = "number"))]
    bytes: u64,
    /// The followed sources whose secret is not in the export.
    sources: Vec<String>,
    /// Where to download it from, once.
    href: String,
    /// The guide's section on backups.
    guide: String,
}

/// Writes the `.zip` of the memory served by `state`, replacing an export not
/// downloaded yet.
///
/// # Errors
///
/// Errors of [`export::write`]; [`ipse_core::Error::Refused`] when no random token can be
/// made.
pub(super) fn prepare(state: &State) -> Result<ExportView> {
    let root = state
        .gateway
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .vault()
        .root()
        .to_path_buf();
    let token = super::random()?;
    // The one before is removed first: one copy of the memory at a time.
    drop(
        state
            .export
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(),
    );
    forget_stale();
    let path = std::env::temp_dir().join(format!("{PREFIX}{token}.zip"));
    let written = export::write(&root, &path)?;
    let name = format!("Ipse {}.zip", jiff::ZonedDateTime::now().date());
    let view = ExportView {
        file: name.clone(),
        bytes: written.bytes,
        sources: written.sources,
        href: format!("/api/{DOWNLOAD}{token}"),
        guide: export::BACKUPS_GUIDE.to_owned(),
    };
    *state.export.lock().unwrap_or_else(PoisonError::into_inner) = Some(Pending {
        token,
        path: written.path,
        name,
    });
    Ok(view)
}

/// What the name of an export's file starts with, in the temporary folder.
const PREFIX: &str = "ipse-export-";

/// Removes the exports a stopped server left in the temporary folder, an hour after
/// they were written: a copy of the memory does not linger there.
fn forget_stale() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.filter_map(std::result::Result::ok) {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > std::time::Duration::from_hours(1));
        if old && entry.file_name().to_string_lossy().starts_with(PREFIX) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Whether `api`, an address under `/api/`, is a download of an export.
pub(super) fn is_download(api: &str) -> bool {
    api.starts_with(DOWNLOAD)
}

/// The `.zip` of the export whose token ends `api`, sent once; `None` when there is no
/// such export.
pub(super) fn download(api: &str, state: &State) -> Option<Response<Body>> {
    let token = api.strip_prefix(DOWNLOAD)?;
    let pending = {
        let mut slot = state.export.lock().unwrap_or_else(PoisonError::into_inner);
        // `blake3::Hash` compares in constant time.
        let asked = blake3::hash(token.as_bytes());
        if slot
            .as_ref()
            .is_none_or(|p| blake3::hash(p.token.as_bytes()) != asked)
        {
            return None;
        }
        slot.take()?
    };
    let file = std::fs::File::open(&pending.path).ok()?;
    let len = file.metadata().map(|m| m.len()).ok()?;
    let body = Streamed {
        file: tokio::fs::File::from_std(file),
        buffer: vec![0; CHUNK],
        pending,
    };
    let name = body.pending.name.clone();
    let mut response = Response::new(body.boxed());
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(len));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(value) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    Some(response)
}

/// The `.zip`, read as it is sent; removed once the answer is dropped.
struct Streamed {
    file: tokio::fs::File,
    buffer: Vec<u8>,
    /// Dropped after `file`: its file is removed once closed.
    pending: Pending,
}

impl HttpBody for Streamed {
    type Data = Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<std::result::Result<Frame<Bytes>, Self::Error>>> {
        let this = self.get_mut();
        let mut read = ReadBuf::new(&mut this.buffer);
        match Pin::new(&mut this.file).poll_read(cx, &mut read) {
            Poll::Pending => Poll::Pending,
            // A file that can no longer be read ends the answer short: its length says
            // so to the browser, which drops the download.
            Poll::Ready(Err(_)) => Poll::Ready(None),
            Poll::Ready(Ok(())) if read.filled().is_empty() => Poll::Ready(None),
            Poll::Ready(Ok(())) => {
                Poll::Ready(Some(Ok(Frame::data(Bytes::copy_from_slice(read.filled())))))
            }
        }
    }
}
