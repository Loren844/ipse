//! A memory on another machine (issue #317): a NAS or home server running `ipse serve`
//! (decision 0019). The window shows that server's own interface. The app keeps its
//! address in its settings (`memory.json`) and the interface's access code in the
//! system keychain, never in a file, and logs in with it on the server's login page,
//! so the person does not type it each time.

use std::net::{TcpStream, ToSocketAddrs as _};
use std::time::Duration;

use tauri::Url;

/// The service the access codes are filed under in the system keychain, one entry
/// per server, named by its address.
const SERVICE: &str = "ipse-app";

/// How long the server may take to answer before it is said not to.
const REACHING: Duration = Duration::from_secs(5);

/// A memory open on a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Remote {
    /// The server's address, an origin alone: `http://nas.local:7420`.
    pub(crate) origin: Url,
    /// The interface's access code, filled in on the server's login page.
    pub(crate) code: String,
}

/// Why an address is not one the app can open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BadAddress {
    /// Not an `http` or `https` address with a host.
    NotAnAddress,
    /// It names a user or a password, which the app does not send.
    WithCredentials,
}

/// The server's origin in what the person typed: `nas.local:7420` is taken as
/// `http://nas.local:7420`; a path, a query or a fragment is dropped, since the
/// interface is at the server's root.
///
/// # Errors
///
/// [`BadAddress`] when the text is not an `http` or `https` address with a host, or
/// names a user or a password.
pub(crate) fn origin(text: &str) -> Result<Url, BadAddress> {
    let text = text.trim();
    if text.is_empty() {
        return Err(BadAddress::NotAnAddress);
    }
    let with_scheme = if text.contains("://") {
        text.to_owned()
    } else {
        format!("http://{text}")
    };
    let url = Url::parse(&with_scheme).map_err(|_| BadAddress::NotAnAddress)?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return Err(BadAddress::NotAnAddress);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(BadAddress::WithCredentials);
    }
    Url::parse(&url.origin().ascii_serialization()).map_err(|_| BadAddress::NotAnAddress)
}

/// Whether `url` is on the server at `origin`: same scheme, host and port.
pub(crate) fn is_on(url: &Url, origin: &Url) -> bool {
    url.scheme() == origin.scheme()
        && url.host_str() == origin.host_str()
        && url.port_or_known_default() == origin.port_or_known_default()
}

/// Whether something answers at `origin`: a connection to its host and port opens
/// within a few seconds. Blocks meanwhile.
pub(crate) fn answers(origin: &Url) -> bool {
    let (Some(host), Some(port)) = (origin.host_str(), origin.port_or_known_default()) else {
        return false;
    };
    // An IPv6 address keeps its brackets in the URL, not for the system.
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let Ok(addresses) = (host, port).to_socket_addrs() else {
        return false;
    };
    addresses
        .into_iter()
        .any(|address| TcpStream::connect_timeout(&address, REACHING).is_ok())
}

/// Where the access codes of the servers are kept.
pub(crate) trait Codes {
    /// The code kept for `origin`, if any; `None` too when the keychain cannot be read.
    fn get(&self, origin: &Url) -> Option<String>;
    /// Keeps `code` for `origin`. Returns whether it is kept.
    fn set(&self, origin: &Url, code: &str) -> bool;
    /// Forgets the code of `origin`, if one is kept.
    fn forget(&self, origin: &Url);
}

/// The system keychain: Keychain on macOS, Credential Manager on Windows, Secret
/// Service on Linux.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Keychain;

impl Keychain {
    fn entry(origin: &Url) -> Option<keyring::Entry> {
        keyring::Entry::new(SERVICE, &origin.origin().ascii_serialization()).ok()
    }
}

impl Codes for Keychain {
    fn get(&self, origin: &Url) -> Option<String> {
        Self::entry(origin)?
            .get_password()
            .ok()
            .filter(|code| !code.is_empty())
    }

    fn set(&self, origin: &Url, code: &str) -> bool {
        Self::entry(origin).is_some_and(|entry| entry.set_password(code).is_ok())
    }

    fn forget(&self, origin: &Url) {
        if let Some(entry) = Self::entry(origin) {
            let _ = entry.delete_credential();
        }
    }
}

/// Why a memory on a server is not opened at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ask {
    /// No code is kept for it, or the server refused the one kept: the person types it.
    Code,
    /// Nothing answers at its address.
    Unreachable,
}

/// The memory on `origin`, as the app opens it at start: with the code kept for it,
/// when the server answers.
///
/// # Errors
///
/// [`Ask`] says what to ask the person.
pub(crate) fn reopen(
    codes: &impl Codes,
    origin: &Url,
    answers: impl Fn(&Url) -> bool,
) -> Result<Remote, Ask> {
    let code = codes.get(origin).ok_or(Ask::Code)?;
    if !answers(origin) {
        return Err(Ask::Unreachable);
    }
    Ok(Remote {
        origin: origin.clone(),
        code,
    })
}

/// The server refused the code kept for `origin` (it was replaced with `ipse
/// access-code`): it is forgotten, so that the app asks for it again.
pub(crate) fn refused(codes: &impl Codes, origin: &Url) {
    codes.forget(origin);
}

/// What the app does on a page of the server once it has loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OnPage {
    /// The login page: the app fills in the code and sends it, or, when the server
    /// answered that it is not the right code, goes back to ask for it
    /// ([`REFUSED`]).
    LogIn,
    /// Any other page: nothing to do.
    Nothing,
}

/// The address, on the server's origin, that the login script goes to when the
/// server refused the code: the app answers it ([`crate::navigation`]).
pub(crate) const REFUSED: &str = "/app/server/refused";

/// What to do on `url`, loaded in the window while the memory on `origin` is open.
pub(crate) fn on_page(url: &Url, origin: &Url) -> OnPage {
    if is_on(url, origin) && url.path() == "/login" {
        OnPage::LogIn
    } else {
        OnPage::Nothing
    }
}

/// The script run on the server's login page (`crates/ipse/src/ui/serve.rs`): when
/// the page says the code was wrong, it goes to [`REFUSED`]; when it asks for the code,
/// it fills `code` in and sends the form, once. A page without the form (no code made
/// on the server yet) stays as it is: it says what to do.
pub(crate) fn log_in_script(code: &str) -> String {
    // JSON is a JavaScript string literal: the code cannot end the string.
    let code = serde_json::to_string(code).unwrap_or_else(|_| "\"\"".to_owned());
    format!(
        "(() => {{\n\
         if (document.querySelector('.wrong')) {{ location.href = location.origin + '{REFUSED}'; return; }}\n\
         const form = document.querySelector('form[action=\"/login\"]');\n\
         const input = form && form.querySelector('input[name=\"code\"]');\n\
         if (!input || form.dataset.ipseApp) return;\n\
         form.dataset.ipseApp = 'sent';\n\
         input.value = {code};\n\
         form.submit();\n\
         }})();"
    )
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    /// Codes kept in memory, as the keychain keeps them.
    #[derive(Default)]
    struct Kept(RefCell<HashMap<String, String>>);

    impl Codes for Kept {
        fn get(&self, origin: &Url) -> Option<String> {
            self.0.borrow().get(origin.as_str()).cloned()
        }
        fn set(&self, origin: &Url, code: &str) -> bool {
            self.0
                .borrow_mut()
                .insert(origin.as_str().to_owned(), code.to_owned());
            true
        }
        fn forget(&self, origin: &Url) {
            self.0.borrow_mut().remove(origin.as_str());
        }
    }

    #[test]
    fn the_address_is_the_servers_origin() {
        assert_eq!(
            origin("http://nas.local:7420").unwrap().as_str(),
            "http://nas.local:7420/"
        );
        assert_eq!(
            origin("  nas.local:7420/login?x=1#top ").unwrap().as_str(),
            "http://nas.local:7420/"
        );
        assert_eq!(
            origin("https://ipse.example.org/").unwrap().as_str(),
            "https://ipse.example.org/"
        );
        assert_eq!(
            origin("HTTPS://IPSE.example.org:443").unwrap().as_str(),
            "https://ipse.example.org/"
        );
        assert_eq!(
            origin("http://[::1]:7420").unwrap().as_str(),
            "http://[::1]:7420/"
        );
        assert_eq!(origin(""), Err(BadAddress::NotAnAddress));
        assert_eq!(origin("ftp://nas.local"), Err(BadAddress::NotAnAddress));
        assert_eq!(origin("file:///etc"), Err(BadAddress::NotAnAddress));
        assert_eq!(origin("http://"), Err(BadAddress::NotAnAddress));
        assert_eq!(
            origin("http://me:secret@nas.local:7420"),
            Err(BadAddress::WithCredentials)
        );
    }

    #[test]
    fn a_page_is_on_the_server_by_scheme_host_and_port() {
        let nas = origin("http://nas.local:7420").unwrap();
        assert!(is_on(&url("http://nas.local:7420/people/x?y"), &nas));
        assert!(!is_on(&url("https://nas.local:7420/"), &nas));
        assert!(!is_on(&url("http://nas.local:7421/"), &nas));
        assert!(!is_on(&url("http://nas.local.evil.org:7420/"), &nas));
        let proxy = origin("https://ipse.example.org").unwrap();
        assert!(is_on(&url("https://ipse.example.org:443/login"), &proxy));
    }

    #[test]
    fn the_login_page_gets_the_code() {
        let nas = origin("http://nas.local:7420").unwrap();
        assert_eq!(
            on_page(&url("http://nas.local:7420/login"), &nas),
            OnPage::LogIn
        );
        assert_eq!(
            on_page(&url("http://nas.local:7420/login?next=%2Foauth"), &nas),
            OnPage::LogIn
        );
        assert_eq!(
            on_page(&url("http://nas.local:7420/"), &nas),
            OnPage::Nothing
        );
        assert_eq!(
            on_page(&url("http://elsewhere:7420/login"), &nas),
            OnPage::Nothing
        );
        let script = log_in_script("ab\"c'</script>");
        assert!(
            script.contains(r#"input.value = "ab\"c'</script>";"#),
            "{script}"
        );
        assert!(script.contains(REFUSED));
        assert!(script.contains(".wrong"));
    }

    #[test]
    fn a_kept_code_opens_the_memory_until_refused() {
        let codes = Kept::default();
        let nas = origin("http://nas.local:7420").unwrap();
        assert_eq!(reopen(&codes, &nas, |_| true), Err(Ask::Code));
        assert!(codes.set(&nas, "first"));
        assert_eq!(
            reopen(&codes, &nas, |_| true),
            Ok(Remote {
                origin: nas.clone(),
                code: "first".to_owned()
            })
        );
        assert_eq!(reopen(&codes, &nas, |_| false), Err(Ask::Unreachable));
        // Replaced on the server: refused, forgotten, asked again.
        refused(&codes, &nas);
        assert_eq!(reopen(&codes, &nas, |_| true), Err(Ask::Code));
        // Another server keeps its own.
        let other = origin("https://ipse.example.org").unwrap();
        assert!(codes.set(&other, "second"));
        refused(&codes, &nas);
        assert_eq!(codes.get(&other).as_deref(), Some("second"));
    }

    #[test]
    fn a_server_answers_when_its_port_is_open() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(answers(
            &origin(&format!("http://127.0.0.1:{port}")).unwrap()
        ));
        drop(listener);
        assert!(!answers(
            &origin(&format!("http://127.0.0.1:{port}")).unwrap()
        ));
    }
}
