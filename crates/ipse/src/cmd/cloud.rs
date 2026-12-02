//! `ipse google` and `ipse microsoft`: connect an account with the provider's own
//! sign-in page, list and remove accounts (`docs/connectors/google.md`,
//! `docs/connectors/microsoft.md`).
//!
//! Signing in (OAuth 2.0 for installed apps): Ipse opens the provider's page in the
//! person's browser and waits, on this computer only (`127.0.0.1`, a port chosen by
//! the system), for the provider to send the browser back with a one-time code, bound
//! to a PKCE challenge and a random state. The tokens go straight to the system
//! keychain: never to a file, a log, the history or a message.

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ipse_core::connector::{
    INSTANCES_FILE, Instance, Instances, Outcome, SecretStore, SyncState, secret_key,
};
use ipse_core::vault::{Source, Vault};
use ipse_core::{Error, Result};
use ipse_protocol::Secret;
use serde_json::Value;

use super::calendar::DEFAULT_EVERY;
use super::dav::{Connected, NotConnected, choose, found, sync_once};
use super::sync::outcome_lines;
use crate::connectors::cloud::oauth::{Https, Provider, SignedIn, Tokens, pkce};
use crate::connectors::cloud::{TOKENS_SECRET, http::Failure};
use crate::keychain::secrets;

/// How long Ipse waits for the person to sign in.
pub(crate) const SIGN_IN_WAIT: Duration = Duration::from_mins(10);

/// Why a sign-in did not give tokens.
#[derive(Debug)]
pub(crate) enum NotSignedIn {
    /// This copy of Ipse was built without the provider's app identifier.
    NoApp,
    /// The person cancelled, or refused Ipse's access.
    Cancelled,
    /// Nobody signed in in time.
    TimedOut,
    /// The provider refused the code, or could not be reached.
    Refused(Failure),
    /// This computer could not listen for the answer, or make a random code.
    Local,
}

/// A sign-in waiting for the provider's answer.
pub(crate) struct SignIn {
    provider: Provider,
    client: (String, Option<String>),
    verifier: String,
    state: String,
    redirect: String,
    listener: TcpListener,
    /// The provider's sign-in page, to open in the person's browser.
    pub(crate) url: String,
}

impl std::fmt::Debug for SignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SignIn(hidden)")
    }
}

/// Starts signing in to `provider`: listens on this computer for the answer and gives
/// the address of the provider's page.
///
/// # Errors
///
/// [`NotSignedIn::NoApp`] when this copy of Ipse has no app identifier for the
/// provider; [`NotSignedIn::Local`] when it cannot listen or make a random code.
pub(crate) fn begin(provider: Provider) -> std::result::Result<SignIn, NotSignedIn> {
    let client = provider.client().ok_or(NotSignedIn::NoApp)?;
    let mut random = [0_u8; 64];
    getrandom::fill(&mut random).map_err(|_| NotSignedIn::Local)?;
    let mut seed = [0_u8; 32];
    seed.copy_from_slice(&random[..32]);
    let (verifier, challenge) = pkce(&seed);
    let state = blake3::hash(&random[32..]).to_hex()[..32].to_owned();
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| NotSignedIn::Local)?;
    let port = listener
        .local_addr()
        .map_err(|_| NotSignedIn::Local)?
        .port();
    let redirect = format!("http://127.0.0.1:{port}/");
    let url = provider.authorize_url(&client.0, &redirect, &state, &challenge);
    Ok(SignIn {
        provider,
        client,
        verifier,
        state,
        redirect,
        listener,
        url,
    })
}

impl SignIn {
    /// Waits, at most `timeout`, for the browser to come back with the provider's
    /// answer, shows the person a page in their language, and exchanges the code.
    ///
    /// # Errors
    ///
    /// [`NotSignedIn`]: cancelled, timed out, refused.
    pub(crate) fn wait(
        self,
        timeout: Duration,
        french: bool,
    ) -> std::result::Result<SignedIn, NotSignedIn> {
        self.listener
            .set_nonblocking(true)
            .map_err(|_| NotSignedIn::Local)?;
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            let stream = match self.listener.accept() {
                Ok((stream, _)) => stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(200));
                    continue;
                }
                Err(_) => return Err(NotSignedIn::Local),
            };
            if let Some(outcome) = self.answer(stream, french) {
                return outcome;
            }
        }
        Err(NotSignedIn::TimedOut)
    }

    /// Answers one request to the listener. `None` when it is not the provider's
    /// answer (a browser asking for an icon, a wrong state): Ipse keeps waiting.
    fn answer(
        &self,
        mut stream: TcpStream,
        french: bool,
    ) -> Option<std::result::Result<SignedIn, NotSignedIn>> {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let query = read_query(&mut stream);
        let parameter = |name: &str| query.as_deref().and_then(|q| crate::ui::parameter(q, name));
        if parameter("state").as_deref() != Some(self.state.as_str()) {
            reply(&mut stream, 404, "");
            return None;
        }
        let name = self.provider.name;
        let Some(code) = parameter("code") else {
            reply(&mut stream, 200, &page(french, Page::Cancelled, name));
            return Some(Err(NotSignedIn::Cancelled));
        };
        let exchanged = self.provider.exchange(
            &Https(name),
            (&self.client.0, self.client.1.as_deref()),
            &code,
            &self.verifier,
            &self.redirect,
            jiff::Timestamp::now().as_second(),
        );
        let shown = if exchanged.is_ok() {
            Page::Connected
        } else {
            Page::Failed
        };
        reply(&mut stream, 200, &page(french, shown, name));
        Some(exchanged.map_err(NotSignedIn::Refused))
    }
}

/// The query of the request's first line, `GET /?code=…&state=… HTTP/1.1`.
fn read_query(stream: &mut TcpStream) -> Option<String> {
    let mut buffer = [0_u8; 8192];
    let mut read = 0;
    while read < buffer.len() {
        match stream.read(&mut buffer[read..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => read += n,
        }
        if buffer[..read].windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    let text = std::str::from_utf8(&buffer[..read]).ok()?;
    let target = text
        .lines()
        .next()?
        .strip_prefix("GET ")?
        .split(' ')
        .next()?;
    let (path, query) = target.split_once('?')?;
    (path == "/").then(|| query.to_owned())
}

fn reply(stream: &mut TcpStream, status: u16, html: &str) {
    let reason = if status == 200 { "OK" } else { "Not Found" };
    let _ = write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = stream.flush();
}

#[derive(Debug, Clone, Copy)]
enum Page {
    Connected,
    Cancelled,
    Failed,
}

/// The page the browser shows once the provider sent it back.
fn page(french: bool, page: Page, provider: &str) -> String {
    let (title, line) = match (page, french) {
        (Page::Connected, false) => (
            format!("Ipse is connected to your {provider} account"),
            "You can close this tab and go back to Ipse, where you choose the calendars and address books to follow.".to_owned(),
        ),
        (Page::Connected, true) => (
            format!("Ipse est connecté à votre compte {provider}"),
            "Vous pouvez fermer cet onglet et revenir à Ipse, où vous choisissez les agendas et les carnets d'adresses à suivre.".to_owned(),
        ),
        (Page::Cancelled, false) => (
            "The sign-in was cancelled".to_owned(),
            format!("Ipse has no access to your {provider} account. You can close this tab."),
        ),
        (Page::Cancelled, true) => (
            "La connexion a été annulée".to_owned(),
            format!("Ipse n'a pas accès à votre compte {provider}. Vous pouvez fermer cet onglet."),
        ),
        (Page::Failed, false) => (
            "The sign-in did not work".to_owned(),
            format!("{provider} did not confirm the sign-in. Close this tab and try again from Ipse."),
        ),
        (Page::Failed, true) => (
            "La connexion n'a pas abouti".to_owned(),
            format!("{provider} n'a pas confirmé la connexion. Fermez cet onglet et réessayez depuis Ipse."),
        ),
    };
    let lang = if french { "fr" } else { "en" };
    format!(
        "<!doctype html><html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Ipse</title><style>body{{font:16px/1.5 system-ui,sans-serif;max-width:32rem;margin:15vh auto;padding:0 1rem;color:#1d1d1f;background:#fbfaf7}}@media (prefers-color-scheme:dark){{body{{color:#ecebe8;background:#1b1a18}}}}h1{{font-size:1.3rem}}</style></head><body><h1>{title}</h1><p>{line}</p></body></html>"
    )
}

/// Connects the account `signed` gave: keeps its tokens in `secrets`, finds its
/// calendars and address books, and keeps the account when that worked. Nothing is
/// followed until [`choose`].
pub(crate) fn connect(
    vault: &Vault,
    provider: Provider,
    signed: &SignedIn,
    every: ipse_core::time::SignedDuration,
    secrets: &dyn SecretStore,
) -> std::result::Result<Connected, NotConnected> {
    let root = vault.root();
    let mut instances = Instances::load(root)?;
    if let Some(email) = &signed.email
        && let Some(existing) = accounts(&instances, provider)
            .find(|i| i.config.get("account").and_then(Value::as_str) == Some(email.as_str()))
    {
        // Signed in again: the new tokens replace the old ones.
        keep(root, &existing.id, &signed.tokens, secrets)?;
        return Err(NotConnected::Already(existing.name.clone()));
    }
    let name = match &signed.email {
        Some(email) => format!("{} ({email})", provider.name),
        None => provider.name.to_owned(),
    };
    let mut instance = instances.new_instance(provider.id, &name, every)?;
    if let Some(email) = &signed.email {
        instance
            .config
            .insert("account".to_owned(), Value::String(email.clone()));
    }
    keep(root, &instance.id, &signed.tokens, secrets)?;
    let synced = match sync_once(vault, &instance, secrets, true) {
        Ok(synced) => synced,
        Err(e) => {
            forget(root, &instance, secrets)?;
            return Err(NotConnected::Other(e));
        }
    };
    if !matches!(synced.outcome, Outcome::Done(_)) {
        revoke(provider, root, &instance.id, secrets);
        forget(root, &instance, secrets)?;
        return Err(NotConnected::Failed(Box::new(synced)));
    }
    let found = found(vault, &instance.id)?;
    instances.add(instance.clone())?;
    let history = vault.history()?;
    let mut change = history.change(Source::Person)?;
    change.touched(&root.join(INSTANCES_FILE));
    change.commit(&format!("Connect a {} account", provider.name))?;
    Ok(Connected { instance, found })
}

fn keep(root: &Path, id: &str, tokens: &Tokens, secrets: &dyn SecretStore) -> Result<()> {
    let json = serde_json::to_string(tokens)
        .map_err(|_| Error::Refused("The sign-in could not be kept.".to_owned()))?;
    secrets.set(&secret_key(root, id, TOKENS_SECRET), &Secret::new(json))
}

/// Revokes the tokens of the account `id` where the provider allows it. Returns
/// whether it did.
fn revoke(provider: Provider, root: &Path, id: &str, secrets: &dyn SecretStore) -> bool {
    secrets
        .get(&secret_key(root, id, TOKENS_SECRET))
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str::<Tokens>(s.expose()).ok())
        .is_some_and(|tokens| provider.revoke(&Https(provider.name), &tokens))
}

/// Stops following the account `id`: its tokens are revoked where the provider
/// allows it (Google) and leave the keychain; its events and contacts stay. Returns
/// the account, and whether the provider revoked the access.
///
/// # Errors
///
/// [`Error::Refused`] when no such account is connected; errors of the keychain, the
/// list of sources or the history.
pub(crate) fn disconnect(
    vault: &Vault,
    id: &str,
    secrets: &dyn SecretStore,
) -> Result<(Instance, bool)> {
    let root = vault.root();
    let mut instances = Instances::load(root)?;
    let instance = instances
        .get(id)
        .cloned()
        .ok_or_else(|| Error::Refused(format!("There is no account {id:?}.")))?;
    let provider = crate::connectors::cloud::provider(&instance.connector)
        .ok_or_else(|| Error::Refused(format!("There is no account {id:?}.")))?;
    let revoked = revoke(provider, root, id, secrets);
    instances.remove(id)?;
    forget(root, &instance, secrets)?;
    let history = vault.history()?;
    let mut change = history.change(Source::Person)?;
    change.touched(&root.join(INSTANCES_FILE));
    change.commit(&format!("Disconnect a {} account", provider.name))?;
    Ok((instance, revoked))
}

fn forget(root: &Path, instance: &Instance, secrets: &dyn SecretStore) -> Result<()> {
    secrets.delete(&secret_key(root, &instance.id, TOKENS_SECRET))?;
    SyncState::load(root)?.forget(&instance.id)
}

fn accounts(instances: &Instances, provider: Provider) -> impl Iterator<Item = &Instance> {
    instances
        .list()
        .iter()
        .filter(move |i| i.connector == provider.id)
}

/// `ipse google add`, `ipse microsoft add`: opens the provider's sign-in page, then
/// follows every calendar and address book found.
pub(crate) fn add(provider: Provider, vault: Option<PathBuf>) -> Result<()> {
    let vault = open(vault)?;
    let sign_in = begin(provider).map_err(|e| refused(provider, &e))?;
    println!("Sign in to {} in your browser:", provider.name);
    println!("{}", sign_in.url);
    let _ = crate::ui::open_browser(&sign_in.url);
    println!("Waiting for the sign-in (Ctrl+C stops)…");
    let signed = sign_in
        .wait(SIGN_IN_WAIT, false)
        .map_err(|e| refused(provider, &e))?;
    let store = secrets();
    let Connected { instance, found } =
        match connect(&vault, provider, &signed, DEFAULT_EVERY, &*store) {
            Ok(connected) => connected,
            Err(NotConnected::Already(name)) => {
                println!(
                    "This account was already connected, as {name:?}: its sign-in is renewed."
                );
                return Ok(());
            }
            Err(NotConnected::Failed(synced)) => {
                return Err(Error::Refused(outcome_lines(&synced).join(" ")));
            }
            Err(NotConnected::BadAddress(message)) => return Err(Error::Refused(message)),
            Err(NotConnected::Other(error)) => return Err(error),
        };
    for f in &found {
        let kind = match f.kind {
            crate::connectors::dav::Kind::Calendar => "calendar",
            crate::connectors::dav::Kind::Contacts => "address book",
        };
        println!("Found the {kind} {:?}.", f.name);
    }
    let all: Vec<String> = found.iter().map(|f| f.url.clone()).collect();
    let synced = choose(&vault, &instance.id, &all, &*store)?;
    for line in outcome_lines(&synced) {
        println!("{line}");
    }
    println!(
        "Connected {:?} ({}). It syncs when `ipse sync --due` runs, or on its own while the app is open.",
        instance.name, instance.id
    );
    Ok(())
}

/// `ipse google list`, `ipse microsoft list`.
pub(crate) fn list(provider: Provider, vault: Option<PathBuf>) -> Result<()> {
    let vault = open(vault)?;
    let instances = Instances::load(vault.root())?;
    let mut any = false;
    for instance in accounts(&instances, provider) {
        any = true;
        let followed = super::dav::chosen(instance).map_or(0, |c| c.len());
        println!("{}  {}  {followed} followed", instance.id, instance.name);
    }
    if !any {
        println!(
            "No {} account connected yet. Connect one with `ipse {} add`.",
            provider.name, provider.id
        );
    }
    Ok(())
}

/// `ipse google remove`, `ipse microsoft remove`.
pub(crate) fn remove(id: &str, vault: Option<PathBuf>) -> Result<()> {
    let vault = open(vault)?;
    let (instance, revoked) = disconnect(&vault, id, &*secrets())?;
    println!(
        "Disconnected {:?}. Its events and contacts stay in your memory.",
        instance.name
    );
    if !revoked {
        println!(
            "To remove Ipse from the apps that may use your account, see https://account.live.com/consent/Manage (personal) or https://myapps.microsoft.com (work or school)."
        );
    }
    Ok(())
}

fn refused(provider: Provider, why: &NotSignedIn) -> Error {
    Error::Refused(match why {
        NotSignedIn::NoApp => format!(
            "This copy of Ipse was built without a {} app: set IPSE_{}_CLIENT_ID (see docs/connectors/{}.md).",
            provider.name,
            provider.id.to_ascii_uppercase(),
            provider.id
        ),
        NotSignedIn::Cancelled => "The sign-in was cancelled.".to_owned(),
        NotSignedIn::TimedOut => "Nobody signed in within 10 minutes.".to_owned(),
        NotSignedIn::Refused(failure) => failure.message(false),
        NotSignedIn::Local => "This computer could not wait for the sign-in.".to_owned(),
    })
}

fn open(vault: Option<PathBuf>) -> Result<Vault> {
    Vault::open(&vault.unwrap_or_else(|| PathBuf::from(".")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_providers_answer_is_read() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let send = |line: &str| {
            let line = line.to_owned();
            std::thread::spawn(move || {
                let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                write!(stream, "{line}\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
                let mut answer = String::new();
                let _ = stream.read_to_string(&mut answer);
                answer
            })
        };
        let asked = send("GET /?state=abc&code=4%2F0A HTTP/1.1");
        let (mut stream, _) = listener.accept().unwrap();
        assert_eq!(
            read_query(&mut stream).as_deref(),
            Some("state=abc&code=4%2F0A")
        );
        reply(&mut stream, 200, &page(true, Page::Connected, "Google"));
        drop(stream);
        let answer = asked.join().unwrap();
        assert!(answer.starts_with("HTTP/1.1 200 OK"));
        assert!(answer.contains("Ipse est connecté à votre compte Google"));
        assert!(answer.contains("Cache-Control: no-store"));

        let icon = send("GET /favicon.ico HTTP/1.1");
        let (mut stream, _) = listener.accept().unwrap();
        assert_eq!(read_query(&mut stream), None);
        drop(stream);
        let _ = icon.join();
    }

    #[test]
    fn a_wrong_state_is_not_the_answer() {
        let Ok(sign_in) = begin(crate::connectors::cloud::GOOGLE).or_else(|_| {
            // Built without an app: a stand-in to test the waiting.
            let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| ())?;
            let port = listener.local_addr().map_err(|_| ())?.port();
            Ok::<_, ()>(SignIn {
                provider: crate::connectors::cloud::GOOGLE,
                client: ("app".into(), Some("s".into())),
                verifier: "v".into(),
                state: "right".into(),
                redirect: format!("http://127.0.0.1:{port}/"),
                listener,
                url: String::new(),
            })
        }) else {
            return;
        };
        let port = sign_in.listener.local_addr().unwrap().port();
        let state = sign_in.state.clone();
        let asker = std::thread::spawn(move || {
            for target in [
                "/?state=wrong&code=x".to_owned(),
                format!("/?state={state}&error=access_denied"),
            ] {
                let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                write!(stream, "GET {target} HTTP/1.1\r\n\r\n").unwrap();
                let mut answer = String::new();
                let _ = stream.read_to_string(&mut answer);
            }
        });
        let outcome = sign_in.wait(Duration::from_secs(10), false);
        asker.join().unwrap();
        assert!(matches!(outcome, Err(NotSignedIn::Cancelled)));
    }
}
