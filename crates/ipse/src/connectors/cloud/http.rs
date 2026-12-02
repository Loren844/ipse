//! Requests to Google's and Microsoft's APIs: `GET` with the person's access token,
//! only to the provider's own API host, no redirect followed. Behind [`Api`], so that
//! the connectors are tested on recorded answers.
//!
//! The token never appears in a message or a log.

use std::time::Duration;

use ipse_protocol::ErrorCode;
use serde_json::Value;
use ureq::http::{Request, header};

/// The largest answer read: a page of events or contacts is far below it.
const MAX_BYTES: u64 = 32 * 1024 * 1024;

/// A failure, in words for the person, never quoting a token or an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) code: ErrorCode,
    pub(crate) retry_after: Option<String>,
    en: String,
    fr: String,
}

impl Failure {
    pub(crate) fn new(code: ErrorCode, en: impl Into<String>, fr: impl Into<String>) -> Self {
        Self {
            code,
            retry_after: None,
            en: en.into(),
            fr: fr.into(),
        }
    }

    /// The failure in the person's language.
    pub(crate) fn message(&self, french: bool) -> String {
        if french { &self.fr } else { &self.en }.clone()
    }

    /// The provider cannot be reached, or failed.
    pub(crate) fn unreachable(provider: &str) -> Self {
        Self::new(
            ErrorCode::Unavailable,
            format!("{provider} could not be reached. Ipse will try again later."),
            format!("{provider} n'a pas pu être joint. Ipse réessaiera plus tard."),
        )
    }

    /// The provider refused the access: signed out, or Ipse's access removed.
    pub(crate) fn refused(provider: &str) -> Self {
        Self::new(
            ErrorCode::Auth,
            format!(
                "{provider} no longer gives Ipse access to this account. Connect it again in Sources."
            ),
            format!(
                "{provider} ne donne plus accès à ce compte à Ipse. Connectez-le à nouveau dans Sources."
            ),
        )
    }

    /// An answer Ipse cannot read.
    pub(crate) fn unreadable(provider: &str) -> Self {
        Self::new(
            ErrorCode::Internal,
            format!("{provider} gave an answer Ipse cannot read. Ipse will try again later."),
            format!(
                "{provider} a donné une réponse qu'Ipse ne sait pas lire. Ipse réessaiera plus tard."
            ),
        )
    }

    fn slow_down(provider: &str, retry_after: Option<String>) -> Self {
        Self {
            retry_after,
            ..Self::new(
                ErrorCode::RateLimited,
                format!("{provider} asks Ipse to slow down. Ipse will try again later."),
                format!("{provider} demande à Ipse de ralentir. Ipse réessaiera plus tard."),
            )
        }
    }
}

/// What the API answered: a success or a status the caller reads (`410`, a `400`
/// about a sync token). 401, 403, 429 and 5xx are failures, never answers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Answer {
    pub(crate) status: u16,
    pub(crate) body: Value,
}

impl Answer {
    /// Whether the status is a success.
    pub(crate) fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// A provider's API, as the connectors read it.
pub(crate) trait Api {
    /// `GET url`, with `headers`, and its JSON answer.
    ///
    /// # Errors
    ///
    /// A [`Failure`] for the person: unreachable, access refused, slow down.
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Answer, Failure>;
}

/// The real API, over HTTPS.
pub(crate) struct Client {
    agent: ureq::Agent,
    authorization: String,
    /// Every address asked must start with one of them: the token goes nowhere else.
    bases: &'static [&'static str],
    provider: &'static str,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Client(hidden)")
    }
}

/// An agent for the providers' HTTPS endpoints.
pub(crate) fn agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_mins(2)))
        .user_agent(concat!("Ipse/", env!("CARGO_PKG_VERSION")));
    ureq::Agent::new_with_config(config.build())
}

impl Client {
    /// A client for `provider`'s API at `bases`, with `token`.
    pub(crate) fn new(provider: &'static str, bases: &'static [&'static str], token: &str) -> Self {
        Self {
            agent: agent(),
            authorization: format!("Bearer {token}"),
            bases,
            provider,
        }
    }
}

impl Api for Client {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Answer, Failure> {
        let provider = self.provider;
        if !self.bases.iter().any(|base| url.starts_with(base)) {
            return Err(Failure::unreadable(provider));
        }
        let mut request = Request::get(url)
            .header(header::AUTHORIZATION, &self.authorization)
            .header(header::ACCEPT, "application/json");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request
            .body(())
            .map_err(|_| Failure::unreadable(provider))?;
        let response = self
            .agent
            .run(request)
            .map_err(|_| Failure::unreachable(provider))?;
        let status = response.status().as_u16();
        match status {
            401 | 403 => return Err(Failure::refused(provider)),
            429 => {
                return Err(Failure::slow_down(
                    provider,
                    retry_after(response.headers()),
                ));
            }
            500.. => return Err(Failure::unreachable(provider)),
            _ => {}
        }
        let text = response
            .into_body()
            .into_with_config()
            .limit(MAX_BYTES)
            .read_to_string()
            .map_err(|_| Failure::unreachable(provider))?;
        let body = serde_json::from_str(&text).unwrap_or(Value::Null);
        Ok(Answer { status, body })
    }
}

/// `Retry-After` in seconds, as the protocol's duration (`90s`).
fn retry_after(headers: &ureq::http::HeaderMap) -> Option<String> {
    let seconds: u64 = headers
        .get(header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()?;
    Some(format!("{seconds}s"))
}

/// Recorded answers, by address, for the tests.
#[cfg(test)]
pub(crate) mod recorded {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use super::{Answer, Api, Failure};

    /// Answers each address asked with what was recorded for it, and remembers what
    /// was asked.
    #[derive(Default)]
    pub(crate) struct Recorded {
        answers: BTreeMap<String, Answer>,
        pub(crate) asked: RefCell<Vec<String>>,
    }

    impl Recorded {
        pub(crate) fn answer(mut self, url: &str, status: u16, body: &str) -> Self {
            let body = serde_json::from_str(body).expect("recorded answers are JSON");
            self.answers.insert(url.to_owned(), Answer { status, body });
            self
        }
    }

    impl Api for Recorded {
        fn get(&self, url: &str, _headers: &[(&str, &str)]) -> Result<Answer, Failure> {
            self.asked.borrow_mut().push(url.to_owned());
            self.answers
                .get(url)
                .cloned()
                .ok_or_else(|| Failure::unreachable(&format!("nothing recorded for {url}")))
        }
    }
}
