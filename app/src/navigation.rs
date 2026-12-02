//! Where the window may go. It shows two things only: the app's own first screen and
//! the memory's interface, on `127.0.0.1` or on the server the person opened (issue
//! #317). A link to anything else opens in the person's browser, so the window never
//! loads another site. A few addresses are answered by the app itself, on any of them: `/app/switch` (back to the first
//! screen), `/app/quit`, `/app/settings?notifications=on&start=off&updates=on` (the
//! app's own settings, from the interface's Settings), and `/app/update/install` and
//! `/app/update/later` (the person's answer to a new version), and
//! `/app/server/refused` (the server refused the access code kept for it), and
//! `/app/logs` (the folder of the app's log, issue #337).

use tauri::{AppHandle, Manager as _, Url};
use tauri_plugin_opener::OpenerExt as _;

use crate::State;

/// What to do with a navigation of the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Go {
    /// Let the window go there.
    Allow,
    /// Stay where it is.
    Refuse,
    /// Back to the first screen, to open or create another memory.
    Switch,
    /// Quit the app.
    Quit,
    /// Change the app's own settings: notifications, starting with the computer.
    Settings {
        /// Show system notifications, when changed.
        notifications: Option<bool>,
        /// Start with the computer, when changed.
        start: Option<bool>,
        /// Check for updates, when changed.
        updates: Option<bool>,
    },
    /// Install the update found, then start the new version.
    Install,
    /// Not now: stop showing the update until the next check.
    Later,
    /// The server refused the access code: forget it and ask for it again.
    Refused,
    /// Show the folder of the app's log.
    Logs,
    /// Open this address in the person's browser.
    Outside(Url),
}

/// Decides what a navigation to `url` does, `port` being the memory's server on this
/// computer, if one runs, and `remote` the origin of the server open, if one is.
pub(crate) fn decide(url: &Url, port: Option<u16>, remote: Option<&Url>) -> Go {
    let ours = is_the_app(url)
        || is_the_server(url, port)
        || remote.is_some_and(|origin| crate::remote::is_on(url, origin));
    if ours {
        return match url.path() {
            "/app/switch" => Go::Switch,
            "/app/quit" => Go::Quit,
            "/app/settings" => Go::Settings {
                notifications: switch(url, "notifications"),
                start: switch(url, "start"),
                updates: switch(url, "updates"),
            },
            "/app/update/install" => Go::Install,
            "/app/update/later" => Go::Later,
            "/app/logs" => Go::Logs,
            crate::remote::REFUSED => Go::Refused,
            _ => Go::Allow,
        };
    }
    match url.scheme() {
        "about" | "data" | "blob" => Go::Allow,
        "http" | "https" | "mailto" => Go::Outside(url.clone()),
        // Another program's link (`obsidian:`, `file:`…): not from the window.
        _ => Go::Refuse,
    }
}

/// The switch `name` of the query: `on` or `off`; `None` when absent or neither.
fn switch(url: &Url, name: &str) -> Option<bool> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .and_then(|(_, value)| match value.as_ref() {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        })
}

/// The app's own pages: `tauri://localhost`, or `http://tauri.localhost` on Windows.
fn is_the_app(url: &Url) -> bool {
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost"),
        "http" | "https" => url.host_str() == Some("tauri.localhost"),
        _ => false,
    }
}

/// The memory's interface: `http://127.0.0.1` on the server's port.
fn is_the_server(url: &Url, port: Option<u16>) -> bool {
    url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
        && port.is_some()
        && url.port() == port
}

/// Does what [`decide`] said, outside the navigation itself.
pub(crate) fn act(app: &AppHandle, go: Go) {
    match go {
        Go::Allow | Go::Refuse => {}
        Go::Quit => app.exit(0),
        Go::Settings {
            notifications,
            start,
            updates,
        } => crate::prefs::change(app, notifications, start, updates),
        Go::Install => crate::updates::install(app),
        Go::Later => crate::updates::later(app),
        Go::Refused => crate::commands::refused(app),
        Go::Logs => {
            if let Ok(dir) = app.path().app_log_dir() {
                let _ = std::fs::create_dir_all(&dir);
                let log = dir.join(crate::log::FILE);
                let _ = if log.is_file() {
                    app.opener().reveal_item_in_dir(&log)
                } else {
                    app.opener().open_path(dir.to_string_lossy(), None::<&str>)
                };
            }
        }
        Go::Outside(url) => {
            let _ = app.opener().open_url(url.as_str(), None::<&str>);
        }
        Go::Switch => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                app.state::<State>().stop();
                if let (Some(window), Some(url)) =
                    (app.get_webview_window("main"), crate::welcome(true))
                {
                    let _ = window.navigate(url);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn the_app_and_its_server_stay_in_the_window() {
        assert_eq!(
            decide(&url("tauri://localhost/index.html"), None, None),
            Go::Allow
        );
        assert_eq!(
            decide(&url("http://tauri.localhost/index.html"), None, None),
            Go::Allow
        );
        assert_eq!(
            decide(
                &url("http://127.0.0.1:4100/login?code=abc"),
                Some(4100),
                None
            ),
            Go::Allow
        );
        assert_eq!(decide(&url("about:blank"), None, None), Go::Allow);
    }

    #[test]
    fn another_port_or_site_goes_to_the_browser() {
        let other = url("http://127.0.0.1:9999/");
        assert_eq!(decide(&other, Some(4100), None), Go::Outside(other.clone()));
        assert_eq!(decide(&other, None, None), Go::Outside(other));
        let site = url("https://contacts.google.com/");
        assert_eq!(decide(&site, Some(4100), None), Go::Outside(site));
        assert_eq!(
            decide(&url("file:///etc/passwd"), Some(4100), None),
            Go::Refuse
        );
    }

    #[test]
    fn the_app_answers_its_own_addresses() {
        assert_eq!(
            decide(&url("http://127.0.0.1:4100/app/switch"), Some(4100), None),
            Go::Switch
        );
        assert_eq!(
            decide(&url("tauri://localhost/app/quit"), None, None),
            Go::Quit
        );
        assert_eq!(
            decide(
                &url("http://127.0.0.1:4100/app/settings?notifications=off&start=on&updates=off"),
                Some(4100),
                None
            ),
            Go::Settings {
                notifications: Some(false),
                start: Some(true),
                updates: Some(false)
            }
        );
        assert_eq!(
            decide(
                &url("http://127.0.0.1:4100/app/update/install"),
                Some(4100),
                None
            ),
            Go::Install
        );
        assert_eq!(
            decide(&url("tauri://localhost/app/update/later"), None, None),
            Go::Later
        );
        assert_eq!(
            decide(&url("http://127.0.0.1:4100/app/logs"), Some(4100), None),
            Go::Logs
        );
        let elsewhere = url("https://example.org/app/update/install");
        assert_eq!(decide(&elsewhere, Some(4100), None), Go::Outside(elsewhere));
        assert_eq!(
            decide(
                &url("http://127.0.0.1:4100/app/settings?start=maybe"),
                Some(4100),
                None
            ),
            Go::Settings {
                notifications: None,
                start: None,
                updates: None
            }
        );
        // Not from another site.
        let elsewhere = url("https://example.org/app/quit");
        assert_eq!(decide(&elsewhere, Some(4100), None), Go::Outside(elsewhere));
    }

    #[test]
    fn the_server_opened_stays_in_the_window() {
        let nas = crate::remote::origin("http://nas.local:7420").unwrap();
        let on = Some(&nas);
        assert_eq!(decide(&url("http://nas.local:7420/"), None, on), Go::Allow);
        assert_eq!(
            decide(&url("http://nas.local:7420/people/ada?x=1"), None, on),
            Go::Allow
        );
        assert_eq!(
            decide(&url("tauri://localhost/index.html"), None, on),
            Go::Allow
        );
        assert_eq!(
            decide(&url("http://nas.local:7420/app/switch"), None, on),
            Go::Switch
        );
        assert_eq!(
            decide(&url("http://nas.local:7420/app/server/refused"), None, on),
            Go::Refused
        );
        // Another port, scheme or host of it: the browser.
        for other in [
            "http://nas.local:7421/",
            "https://nas.local:7420/",
            "http://nas.local.example.org:7420/",
            "http://127.0.0.1:7420/",
        ] {
            let other = url(other);
            assert_eq!(decide(&other, None, on), Go::Outside(other.clone()));
        }
        // Once closed, no longer.
        let page = url("http://nas.local:7420/");
        assert_eq!(decide(&page, None, None), Go::Outside(page.clone()));
        assert_eq!(decide(&url("file:///etc/passwd"), None, on), Go::Refuse);
        // A proxy's HTTPS, on its default port.
        let proxy = crate::remote::origin("https://ipse.example.org").unwrap();
        assert_eq!(
            decide(
                &url("https://ipse.example.org:443/memory"),
                None,
                Some(&proxy)
            ),
            Go::Allow
        );
    }
}
