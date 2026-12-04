//! Google's OAuth 2.0 for an installed app: the authorize URL the browser
//! opens, what the loopback redirect brought back, and the code exchange that
//! gives a Google ID token. Only the ID token is kept, and only until Firebase
//! has taken it (`firebase::sign_in_with_google`); the app asks for no offline
//! access, so Google sends no refresh token to keep.

use super::config::GoogleClient;
use super::pkce::same_secret;
use super::{error_code, AuthError, Service};
use serde::Deserialize;
use url::Url;

pub const AUTHORIZE_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
/// Enough for Firebase to know the account: an ID token with the email.
const SCOPE: &str = "openid email";
/// The loopback callback's path.
pub const CALLBACK_PATH: &str = "/callback";

/// The redirect URI for a loopback listener on this port.
pub fn redirect_uri(port: u16) -> String {
    format!("http://127.0.0.1:{port}{CALLBACK_PATH}")
}

/// The page the browser opens.
pub fn authorize_url(client_id: &str, redirect_uri: &str, state: &str, challenge: &str) -> Url {
    let mut url = Url::parse(AUTHORIZE_URL).expect("a valid constant URL");
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("prompt", "select_account");
    url
}

/// What one request to the loopback listener means for the sign-in waiting on it.
pub enum Callback {
    /// Google's redirect for this sign-in, with its code.
    Code(String),
    /// Google's redirect for this sign-in, with an error instead.
    Refused(AuthError),
    /// Not this sign-in's redirect (wrong or missing `state`, wrong path, no
    /// code): answer it and keep waiting.
    Ignored,
}

/// Read a request to the listener against the `state` this sign-in sent.
/// Only a matching `state` can end the sign-in.
pub fn classify_callback(url: &Url, expected_state: &str) -> Callback {
    if url.path() != CALLBACK_PATH {
        return Callback::Ignored;
    }
    let param = |name: &str| {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    match param("state") {
        Some(state) if same_secret(&state, expected_state) => {}
        _ => return Callback::Ignored,
    }
    if let Some(code) = param("code").filter(|c| !c.is_empty()) {
        return Callback::Code(code);
    }
    match param("error").as_deref() {
        None | Some("") => Callback::Ignored,
        Some("access_denied") => Callback::Refused(AuthError::Cancelled),
        // Google's policy refusals: an account the client may not serve.
        Some("admin_policy_enforced" | "org_internal") => Callback::Refused(AuthError::NotAllowed),
        Some(other) => Callback::Refused(AuthError::Refused {
            by: Service::Google,
            code: error_code(other),
        }),
    }
}

/// The form for `POST TOKEN_URL` that swaps the code for tokens.
pub fn code_exchange_form(
    client: &GoogleClient,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Vec<(&'static str, String)> {
    vec![
        ("client_id", client.client_id.clone()),
        ("client_secret", client.client_secret.clone()),
        ("code", code.to_string()),
        ("code_verifier", verifier.to_string()),
        ("grant_type", "authorization_code".to_string()),
        ("redirect_uri", redirect_uri.to_string()),
    ]
}

#[derive(Deserialize)]
struct TokenReply {
    id_token: Option<String>,
}

#[derive(Deserialize)]
struct TokenError {
    error: Option<String>,
}

/// The Google ID token from the token endpoint's answer.
pub fn parse_token_reply(status: u16, body: &str) -> Result<String, AuthError> {
    if !(200..300).contains(&status) {
        let code = serde_json::from_str::<TokenError>(body)
            .ok()
            .and_then(|e| e.error)
            .map(|e| error_code(&e))
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(AuthError::Refused {
            by: Service::Google,
            code,
        });
    }
    serde_json::from_str::<TokenReply>(body)
        .ok()
        .and_then(|r| r.id_token)
        .filter(|t| !t.is_empty())
        .ok_or(AuthError::BadReply)
}

/// Swap the code for a Google ID token.
pub async fn exchange_code(
    http: &reqwest::Client,
    client: &GoogleClient,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<String, AuthError> {
    let res = http
        .post(TOKEN_URL)
        .form(&code_exchange_form(client, code, verifier, redirect_uri))
        .send()
        .await
        .map_err(|_| AuthError::Network)?;
    let status = res.status().as_u16();
    let body = res.text().await.map_err(|_| AuthError::Network)?;
    parse_token_reply(status, &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: &str = "0123456789abcdef0123456789abcdef";

    fn classify(path_and_query: &str) -> Callback {
        let url = Url::parse(&format!("http://127.0.0.1:5000{path_and_query}")).unwrap();
        classify_callback(&url, STATE)
    }

    #[test]
    fn the_authorize_url_carries_the_pkce_challenge_and_state() {
        let url = authorize_url("cid", &redirect_uri(5000), STATE, "chal");
        let q: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        let get = |k: &str| q.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("client_id"), Some("cid"));
        assert_eq!(get("redirect_uri"), Some("http://127.0.0.1:5000/callback"));
        assert_eq!(get("code_challenge"), Some("chal"));
        assert_eq!(get("code_challenge_method"), Some("S256"));
        assert_eq!(get("state"), Some(STATE));
        assert_eq!(get("response_type"), Some("code"));
        assert!(get("access_type").is_none());
    }

    #[test]
    fn a_matching_state_with_a_code_is_taken() {
        let Callback::Code(code) = classify(&format!("/callback?state={STATE}&code=4/abc")) else {
            panic!("expected the code");
        };
        assert_eq!(code, "4/abc");
    }

    #[test]
    fn a_state_mismatch_is_rejected() {
        for q in [
            "/callback?code=abc".to_string(),
            "/callback?state=wrong&code=abc".to_string(),
            format!("/callback?state={}&code=abc", &STATE[1..]),
            format!("/callback?state={STATE}x&code=abc"),
            "/callback?state=wrong&error=access_denied".to_string(),
            format!("/other?state={STATE}&code=abc"),
        ] {
            assert!(matches!(classify(&q), Callback::Ignored), "{q}");
        }
    }

    #[test]
    fn google_errors_on_this_sign_in_end_it() {
        assert!(matches!(
            classify(&format!("/callback?state={STATE}&error=access_denied")),
            Callback::Refused(AuthError::Cancelled)
        ));
        assert!(matches!(
            classify(&format!(
                "/callback?state={STATE}&error=admin_policy_enforced"
            )),
            Callback::Refused(AuthError::NotAllowed)
        ));
        assert!(matches!(
            classify(&format!("/callback?state={STATE}")),
            Callback::Ignored
        ));
    }

    #[test]
    fn the_code_exchange_sends_the_verifier() {
        let client = GoogleClient {
            client_id: "cid".into(),
            client_secret: "sec".into(),
        };
        let form = code_exchange_form(&client, "code1", "ver1", "http://127.0.0.1:1/callback");
        let get = |k: &str| form.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("code_verifier"), Some("ver1"));
        assert_eq!(get("code"), Some("code1"));
        assert_eq!(get("grant_type"), Some("authorization_code"));
        assert_eq!(get("client_secret"), Some("sec"));
        assert_eq!(get("redirect_uri"), Some("http://127.0.0.1:1/callback"));
    }

    #[test]
    fn the_token_reply_gives_the_id_token_or_a_plain_error() {
        assert_eq!(
            parse_token_reply(200, r#"{"id_token":"eyJ","access_token":"x"}"#).unwrap(),
            "eyJ"
        );
        assert_eq!(parse_token_reply(200, "{}"), Err(AuthError::BadReply));
        assert_eq!(
            parse_token_reply(
                400,
                r#"{"error":"invalid_grant","error_description":"Bad"}"#
            ),
            Err(AuthError::Refused {
                by: Service::Google,
                code: "invalid_grant".into()
            })
        );
        assert_eq!(
            parse_token_reply(502, "<html>"),
            Err(AuthError::Refused {
                by: Service::Google,
                code: "HTTP 502".into()
            })
        );
    }
}
