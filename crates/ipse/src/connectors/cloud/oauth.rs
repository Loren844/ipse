//! Signing in to Google and Microsoft (OAuth 2.0 for installed apps: authorization
//! code with PKCE `S256`, redirected to this computer), and keeping the access fresh.
//!
//! What Ipse keeps of an account is one secret, [`Tokens`], in the system keychain:
//! the refresh token, the app it was given to, and the last access token with its end.
//! Each session uses the access token while it lasts, and otherwise asks a new one;
//! when the provider renews the refresh token too (Microsoft does at each use), the
//! session hands the new [`Tokens`] back to the core, which replaces the old ones.
//!
//! Only read-only scopes are asked.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ipse_protocol::ErrorCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::http::{Answer, Failure, agent};

/// A provider people sign in to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Provider {
    /// The connector's identifier: `google`.
    pub(crate) id: &'static str,
    /// Its name in messages: `Google`.
    pub(crate) name: &'static str,
    authorize: &'static str,
    token: &'static str,
    /// Where a refresh token is revoked, for providers that offer it.
    revoke: Option<&'static str>,
    /// The scopes asked, separated by spaces.
    scopes: &'static str,
    /// Every API request starts with one of them.
    pub(crate) api: &'static [&'static str],
    /// The variables giving the app's identifier and, for Google, its secret: read when
    /// Ipse runs, else when it was built.
    client_id: (&'static str, Option<&'static str>),
    client_secret: Option<(&'static str, Option<&'static str>)>,
    /// Extra parameters of the sign-in page.
    extra: &'static [(&'static str, &'static str)],
}

/// Google: Calendar and Contacts (People API), read only.
pub(crate) const GOOGLE: Provider = Provider {
    id: "google",
    name: "Google",
    authorize: "https://accounts.google.com/o/oauth2/v2/auth",
    token: "https://oauth2.googleapis.com/token",
    revoke: Some("https://oauth2.googleapis.com/revoke"),
    scopes: "openid email https://www.googleapis.com/auth/calendar.readonly https://www.googleapis.com/auth/contacts.readonly",
    api: &[
        "https://www.googleapis.com/calendar/v3/",
        "https://people.googleapis.com/v1/",
    ],
    client_id: (
        "IPSE_GOOGLE_CLIENT_ID",
        option_env!("IPSE_GOOGLE_CLIENT_ID"),
    ),
    // Google gives installed apps a "secret" that is not one (it ships in every copy)
    // and asks for it anyway.
    client_secret: Some((
        "IPSE_GOOGLE_CLIENT_SECRET",
        option_env!("IPSE_GOOGLE_CLIENT_SECRET"),
    )),
    // A refresh token, and the consent screen each time, so that one always comes.
    extra: &[("access_type", "offline"), ("prompt", "consent")],
};

/// Microsoft 365 and Outlook.com: Calendars and Contacts (Microsoft Graph), read only.
pub(crate) const MICROSOFT: Provider = Provider {
    id: "microsoft",
    name: "Microsoft",
    authorize: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
    token: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
    // Microsoft has no endpoint to revoke one app's token: the person removes Ipse's
    // access from their account's page.
    revoke: None,
    scopes: "openid email offline_access https://graph.microsoft.com/Calendars.Read https://graph.microsoft.com/Contacts.Read",
    api: &["https://graph.microsoft.com/v1.0/"],
    client_id: (
        "IPSE_MICROSOFT_CLIENT_ID",
        option_env!("IPSE_MICROSOFT_CLIENT_ID"),
    ),
    client_secret: None,
    extra: &[("prompt", "select_account")],
};

/// The providers, by connector.
pub(crate) const PROVIDERS: [Provider; 2] = [GOOGLE, MICROSOFT];

/// The provider of `connector`, if it is one.
pub(crate) fn provider(connector: &str) -> Option<Provider> {
    PROVIDERS.into_iter().find(|p| p.id == connector)
}

/// What Ipse keeps of an account, as one secret.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tokens {
    pub(crate) client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) client_secret: Option<String>,
    pub(crate) refresh_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) access_token: Option<String>,
    /// When the access token ends, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) expires_at: Option<i64>,
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tokens(hidden)")
    }
}

/// What a sign-in gave.
#[derive(Debug)]
pub(crate) struct SignedIn {
    pub(crate) tokens: Tokens,
    /// The account's email, from the identity token, when given.
    pub(crate) email: Option<String>,
}

/// Where tokens are asked: the provider's token endpoint, or recorded answers.
pub(crate) trait TokenEndpoint {
    /// `POST url` with a form, and its JSON answer.
    ///
    /// # Errors
    ///
    /// [`Failure::unreachable`] when the endpoint cannot be reached.
    fn post(&self, url: &str, form: &[(&str, &str)]) -> Result<Answer, Failure>;
}

/// The real endpoint, over HTTPS.
pub(crate) struct Https(pub(crate) &'static str);

impl TokenEndpoint for Https {
    fn post(&self, url: &str, form: &[(&str, &str)]) -> Result<Answer, Failure> {
        let response = agent()
            .post(url)
            .header("Accept", "application/json")
            .send_form(form.iter().copied())
            .map_err(|_| Failure::unreachable(self.0))?;
        let status = response.status().as_u16();
        let text = response
            .into_body()
            .into_with_config()
            .limit(1024 * 1024)
            .read_to_string()
            .map_err(|_| Failure::unreachable(self.0))?;
        Ok(Answer {
            status,
            body: serde_json::from_str(&text).unwrap_or(Value::Null),
        })
    }
}

impl Provider {
    /// The app's identifier and secret, when this copy of Ipse has them.
    pub(crate) fn client(&self) -> Option<(String, Option<String>)> {
        let read = |(name, built): (&str, Option<&str>)| {
            std::env::var(name)
                .ok()
                .or_else(|| built.map(str::to_owned))
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let id = read(self.client_id)?;
        let secret = match self.client_secret {
            Some(variable) => Some(read(variable)?),
            None => None,
        };
        Some((id, secret))
    }

    /// The address of the sign-in page.
    pub(crate) fn authorize_url(
        &self,
        client_id: &str,
        redirect: &str,
        state: &str,
        challenge: &str,
    ) -> String {
        let mut url = format!(
            "{}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge={}&code_challenge_method=S256",
            self.authorize,
            encode(client_id),
            encode(redirect),
            encode(self.scopes),
            encode(state),
            encode(challenge),
        );
        for (name, value) in self.extra {
            url.push('&');
            url.push_str(name);
            url.push('=');
            url.push_str(&encode(value));
        }
        url
    }

    /// Exchanges the code the sign-in page gave for tokens.
    ///
    /// # Errors
    ///
    /// [`Failure::refused`] when the provider refuses the code; unreachable.
    pub(crate) fn exchange(
        &self,
        endpoint: &dyn TokenEndpoint,
        client: (&str, Option<&str>),
        code: &str,
        verifier: &str,
        redirect: &str,
        now: i64,
    ) -> Result<SignedIn, Failure> {
        let mut form = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", redirect),
            ("client_id", client.0),
        ];
        if let Some(secret) = client.1 {
            form.push(("client_secret", secret));
        }
        let answer = endpoint.post(self.token, &form)?;
        let granted = self.granted(&answer)?;
        let refresh_token = granted
            .refresh_token
            .ok_or_else(|| Failure::refused(self.name))?;
        Ok(SignedIn {
            email: granted.id_token.as_deref().and_then(email_of),
            tokens: Tokens {
                client_id: client.0.to_owned(),
                client_secret: client.1.map(str::to_owned),
                refresh_token,
                access_token: Some(granted.access_token),
                expires_at: granted.expires_at.map(|seconds| now + seconds),
            },
        })
    }

    /// An access token valid at least one more minute after `now` (seconds since
    /// 1970): the one kept while it lasts, else a new one. Returns the tokens to keep
    /// when they changed.
    ///
    /// # Errors
    ///
    /// [`Failure::refused`] when the provider no longer accepts the refresh token (the
    /// person removed Ipse's access, or changed their password); unreachable.
    pub(crate) fn access(
        &self,
        endpoint: &dyn TokenEndpoint,
        tokens: &Tokens,
        now: i64,
    ) -> Result<(String, Option<Tokens>), Failure> {
        if let (Some(token), Some(end)) = (&tokens.access_token, tokens.expires_at)
            && end > now + 60
        {
            return Ok((token.clone(), None));
        }
        let mut form = vec![
            ("grant_type", "refresh_token"),
            ("refresh_token", tokens.refresh_token.as_str()),
            ("client_id", tokens.client_id.as_str()),
        ];
        if let Some(secret) = &tokens.client_secret {
            form.push(("client_secret", secret));
        }
        if self.client_secret.is_none() {
            // Microsoft asks the scopes again.
            form.push(("scope", self.scopes));
        }
        let granted = self.granted(&endpoint.post(self.token, &form)?)?;
        let renewed = Tokens {
            refresh_token: granted
                .refresh_token
                .unwrap_or_else(|| tokens.refresh_token.clone()),
            access_token: Some(granted.access_token.clone()),
            expires_at: granted.expires_at.map(|seconds| now + seconds),
            ..tokens.clone()
        };
        Ok((granted.access_token, Some(renewed)))
    }

    /// Revokes the refresh token, where the provider allows it. Returns whether it
    /// did.
    pub(crate) fn revoke(&self, endpoint: &dyn TokenEndpoint, tokens: &Tokens) -> bool {
        self.revoke.is_some_and(|url| {
            endpoint
                .post(url, &[("token", tokens.refresh_token.as_str())])
                .is_ok_and(|answer| answer.ok())
        })
    }

    fn granted(&self, answer: &Answer) -> Result<Granted, Failure> {
        let text = |key: &str| {
            answer
                .body
                .get(key)
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        if !answer.ok() {
            return Err(match answer.status {
                400 | 401 => Failure::refused(self.name),
                429 => Failure::new(
                    ErrorCode::RateLimited,
                    format!(
                        "{} asks Ipse to slow down. Ipse will try again later.",
                        self.name
                    ),
                    format!(
                        "{} demande à Ipse de ralentir. Ipse réessaiera plus tard.",
                        self.name
                    ),
                ),
                _ => Failure::unreachable(self.name),
            });
        }
        Ok(Granted {
            access_token: text("access_token").ok_or_else(|| Failure::unreadable(self.name))?,
            refresh_token: text("refresh_token"),
            id_token: text("id_token"),
            expires_at: answer.body.get("expires_in").and_then(Value::as_i64),
        })
    }
}

/// What the token endpoint gave. `expires_at` holds `expires_in` until
/// [`Provider::access`] adds the time.
struct Granted {
    access_token: String,
    refresh_token: Option<String>,
    id_token: Option<String>,
    expires_at: Option<i64>,
}

/// A PKCE verifier and its `S256` challenge, from 32 random bytes.
pub(crate) fn pkce(random: &[u8; 32]) -> (String, String) {
    let verifier = URL_SAFE_NO_PAD.encode(random);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

/// The email an identity token names. The token comes straight from the provider over
/// HTTPS, so its signature is not checked: it only names the account to the person.
fn email_of(id_token: &str) -> Option<String> {
    let payload = id_token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    let claims: Value = serde_json::from_slice(&bytes).ok()?;
    ["email", "preferred_username"]
        .into_iter()
        .find_map(|key| claims.get(key).and_then(Value::as_str))
        .filter(|e| e.contains('@'))
        .map(str::to_owned)
}

/// `text` for a query string: letters, digits and `._-~` as they are, the rest
/// percent-encoded.
pub(crate) fn encode(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    struct Recorded {
        answer: Answer,
        sent: RefCell<Vec<Vec<(String, String)>>>,
    }

    impl Recorded {
        fn new(status: u16, body: &str) -> Self {
            Self {
                answer: Answer {
                    status,
                    body: serde_json::from_str(body).unwrap(),
                },
                sent: RefCell::new(Vec::new()),
            }
        }

        fn sent(&self, key: &str) -> Option<String> {
            self.sent
                .borrow()
                .last()?
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
        }
    }

    impl TokenEndpoint for Recorded {
        fn post(&self, _url: &str, form: &[(&str, &str)]) -> Result<Answer, Failure> {
            self.sent.borrow_mut().push(
                form.iter()
                    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                    .collect(),
            );
            Ok(self.answer.clone())
        }
    }

    fn tokens() -> Tokens {
        Tokens {
            client_id: "app".into(),
            client_secret: None,
            refresh_token: "refresh-1".into(),
            access_token: Some("access-1".into()),
            expires_at: Some(1_000),
        }
    }

    #[test]
    fn the_access_token_is_kept_while_it_lasts() {
        let endpoint = Recorded::new(500, "{}");
        let (token, renewed) = MICROSOFT.access(&endpoint, &tokens(), 900).unwrap();
        assert_eq!((token.as_str(), renewed), ("access-1", None));
        assert!(endpoint.sent.borrow().is_empty());
    }

    #[test]
    fn a_renewed_refresh_token_replaces_the_old_one() {
        let endpoint = Recorded::new(
            200,
            r#"{"access_token":"access-2","refresh_token":"refresh-2","expires_in":3600}"#,
        );
        let (token, renewed) = MICROSOFT.access(&endpoint, &tokens(), 960).unwrap();
        assert_eq!(token, "access-2");
        let renewed = renewed.unwrap();
        assert_eq!(renewed.refresh_token, "refresh-2");
        assert_eq!(renewed.expires_at, Some(960 + 3600));
        assert_eq!(
            endpoint.sent("grant_type").as_deref(),
            Some("refresh_token")
        );
        assert!(endpoint.sent("scope").unwrap().contains("Calendars.Read"));
    }

    #[test]
    fn google_keeps_its_refresh_token() {
        let endpoint = Recorded::new(200, r#"{"access_token":"access-2","expires_in":3599}"#);
        let mut kept = tokens();
        kept.client_secret = Some("not-secret".into());
        let (_, renewed) = GOOGLE.access(&endpoint, &kept, 2_000).unwrap();
        assert_eq!(renewed.unwrap().refresh_token, "refresh-1");
        assert_eq!(
            endpoint.sent("client_secret").as_deref(),
            Some("not-secret")
        );
        assert_eq!(endpoint.sent("scope"), None);
    }

    #[test]
    fn a_refused_refresh_token_asks_to_connect_again() {
        let endpoint = Recorded::new(400, r#"{"error":"invalid_grant"}"#);
        let failure = GOOGLE.access(&endpoint, &tokens(), 2_000).unwrap_err();
        assert_eq!(failure.code, ErrorCode::Auth);
        assert!(!failure.message(false).contains("refresh-1"));
    }

    #[test]
    fn the_code_gives_tokens_and_the_account() {
        let claims = URL_SAFE_NO_PAD.encode(br#"{"email":"ines@example.org","sub":"1"}"#);
        let body = format!(
            r#"{{"access_token":"a","refresh_token":"r","expires_in":3600,"id_token":"h.{claims}.s"}}"#
        );
        let endpoint = Recorded::new(200, &body);
        let signed = GOOGLE
            .exchange(
                &endpoint,
                ("app", Some("s")),
                "code",
                "verifier",
                "http://127.0.0.1:5/",
                0,
            )
            .unwrap();
        assert_eq!(signed.email.as_deref(), Some("ines@example.org"));
        assert_eq!(signed.tokens.refresh_token, "r");
        assert_eq!(endpoint.sent("code_verifier").as_deref(), Some("verifier"));
    }

    #[test]
    fn no_refresh_token_is_refused() {
        let endpoint = Recorded::new(200, r#"{"access_token":"a","expires_in":3600}"#);
        let failure = MICROSOFT
            .exchange(&endpoint, ("app", None), "c", "v", "http://127.0.0.1:5/", 0)
            .unwrap_err();
        assert_eq!(failure.code, ErrorCode::Auth);
    }

    #[test]
    fn pkce_follows_rfc_7636() {
        // Appendix B of RFC 7636.
        let random: [u8; 32] = [
            116, 24, 223, 180, 151, 153, 224, 37, 79, 250, 96, 125, 216, 173, 187, 186, 22, 212,
            37, 77, 105, 214, 191, 240, 91, 88, 5, 88, 83, 132, 141, 121,
        ];
        let (verifier, challenge) = pkce(&random);
        assert_eq!(verifier, "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn the_sign_in_page_asks_only_to_read() {
        let url = MICROSOFT.authorize_url("app", "http://127.0.0.1:5/", "st", "ch");
        assert!(url.starts_with("https://login.microsoftonline.com/common/"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A5%2F"));
        assert!(url.contains("code_challenge_method=S256"));
        for provider in PROVIDERS {
            assert!(!provider.scopes.contains("ReadWrite"));
            for scope in provider.scopes.split(' ') {
                assert!(
                    ["openid", "email", "offline_access"].contains(&scope)
                        || scope.ends_with(".Read")
                        || scope.ends_with(".readonly"),
                    "{scope}"
                );
            }
        }
    }
}
