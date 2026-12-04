//! Firebase Auth over REST: `accounts:signInWithIdp` turns a Google ID token
//! into a Firebase sign-in (an ID token and a refresh token), and the secure
//! token service swaps the refresh token for a fresh ID token before the old
//! one expires. The caller keeps the refresh token in the OS credential store
//! and the ID token only in memory.

use super::config::ProjectConfig;
use super::{error_code, AuthError, Service};
use serde::Deserialize;
use url::Url;

const SIGN_IN_WITH_IDP_URL: &str =
    "https://identitytoolkit.googleapis.com/v1/accounts:signInWithIdp";
const REFRESH_URL: &str = "https://securetoken.googleapis.com/v1/token";
const SIGN_IN_WITH_PASSWORD_URL: &str =
    "https://identitytoolkit.googleapis.com/v1/accounts:signInWithPassword";
/// `signInWithIdp` wants the URI the IdP redirected to; for a token passed in
/// `postBody` Firebase only checks that it is a valid http(s) URI.
const REQUEST_URI: &str = "http://localhost";

/// Refresh this long before an ID token expires. Firebase ID tokens last an
/// hour; five minutes covers a clock a little off and a slow request, so a
/// token is never sent in its last moments and refused on arrival.
pub const REFRESH_MARGIN_MS: i64 = 5 * 60 * 1000;

/// An ID token and when it expires (Unix ms). Held in memory only.
#[derive(Clone)]
pub struct IdToken {
    pub token: String,
    pub expires_at_ms: i64,
}

impl IdToken {
    fn new(token: String, expires_in_s: i64, now_ms: i64) -> Self {
        Self {
            token,
            expires_at_ms: now_ms + expires_in_s.max(0) * 1000,
        }
    }

    /// Still good to send at `now_ms`, with `REFRESH_MARGIN_MS` to spare.
    pub fn usable(&self, now_ms: i64) -> bool {
        now_ms + REFRESH_MARGIN_MS < self.expires_at_ms
    }
}

/// A Firebase sign-in.
pub struct SignIn {
    /// The Firebase user ID (`users/{uid}` in Firestore).
    pub uid: String,
    pub email: String,
    pub id_token: IdToken,
    pub refresh_token: String,
}

/// A refreshed ID token, and the refresh token to keep (Firebase may send a new one).
pub struct Refreshed {
    pub id_token: IdToken,
    pub refresh_token: String,
}

fn with_key(base: &str, api_key: &str) -> Url {
    let mut url = Url::parse(base).expect("a valid constant URL");
    url.query_pairs_mut().append_pair("key", api_key);
    url
}

/// The URL and JSON body of `signInWithIdp` for a Google ID token.
pub fn sign_in_request(cfg: &ProjectConfig, google_id_token: &str) -> (Url, serde_json::Value) {
    let post_body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("id_token", google_id_token)
        .append_pair("providerId", "google.com")
        .finish();
    let body = serde_json::json!({
        "postBody": post_body,
        "requestUri": REQUEST_URI,
        "returnSecureToken": true,
        "returnIdpCredential": false,
    });
    (with_key(SIGN_IN_WITH_IDP_URL, &cfg.api_key), body)
}

/// The URL and JSON body of `signInWithPassword` (#568). The password is in
/// the body only for this one request; it is never stored or logged.
pub fn password_request(
    cfg: &ProjectConfig,
    email: &str,
    password: &str,
) -> (Url, serde_json::Value) {
    let body = serde_json::json!({
        "email": email.trim(),
        "password": password,
        "returnSecureToken": true,
    });
    (with_key(SIGN_IN_WITH_PASSWORD_URL, &cfg.api_key), body)
}

/// Read `signInWithPassword`'s answer: the same reply as `signInWithIdp`,
/// with the refusals an email and password get.
pub fn parse_password_sign_in(status: u16, body: &str, now_ms: i64) -> Result<SignIn, AuthError> {
    if !(200..300).contains(&status) {
        let code = firebase_code(status, body);
        return Err(match code.as_str() {
            "EMAIL_NOT_FOUND"
            | "INVALID_PASSWORD"
            | "INVALID_LOGIN_CREDENTIALS"
            | "INVALID_EMAIL"
            | "MISSING_PASSWORD"
            | "MISSING_EMAIL" => AuthError::WrongPassword,
            "PASSWORD_LOGIN_DISABLED" | "OPERATION_NOT_ALLOWED" => AuthError::PasswordSignInOff,
            "TOO_MANY_ATTEMPTS_TRY_LATER" => AuthError::TooManyAttempts,
            "USER_DISABLED" => AuthError::AccountDisabled,
            _ => AuthError::Refused {
                by: Service::Firebase,
                code,
            },
        });
    }
    parse_sign_in(status, body, now_ms)
}

/// Sign in to the user's own project with email and password (#568).
pub async fn sign_in_with_password(
    http: &reqwest::Client,
    cfg: &ProjectConfig,
    email: &str,
    password: &str,
    now_ms: impl Fn() -> i64,
) -> Result<SignIn, AuthError> {
    let (url, body) = password_request(cfg, email, password);
    let res = http
        .post(url)
        .json(&body)
        .send()
        .await
        .map_err(|_| AuthError::Network)?;
    let status = res.status().as_u16();
    let text = res.text().await.map_err(|_| AuthError::Network)?;
    parse_password_sign_in(status, &text, now_ms())
}

/// The URL and form of a token refresh.
pub fn refresh_request(
    cfg: &ProjectConfig,
    refresh_token: &str,
) -> (Url, Vec<(&'static str, String)>) {
    (
        with_key(REFRESH_URL, &cfg.api_key),
        vec![
            ("grant_type", "refresh_token".to_string()),
            ("refresh_token", refresh_token.to_string()),
        ],
    )
}

#[derive(Deserialize)]
struct ErrorReply {
    error: ErrorBody,
}

#[derive(Deserialize)]
struct ErrorBody {
    #[serde(default)]
    message: String,
}

/// Firebase's error code (`USER_DISABLED` from `"USER_DISABLED : ..."`), or
/// the HTTP status when the body has none.
fn firebase_code(status: u16, body: &str) -> String {
    serde_json::from_str::<ErrorReply>(body)
        .ok()
        .map(|e| error_code(&e.error.message))
        .filter(|c| c != "no code")
        .unwrap_or_else(|| format!("HTTP {status}"))
}

/// Expiry seconds, which Firebase sends as a string ("3600").
fn seconds(raw: &str) -> Option<i64> {
    raw.trim().parse().ok()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SignInReply {
    local_id: String,
    #[serde(default)]
    email: String,
    id_token: String,
    refresh_token: String,
    expires_in: String,
}

/// Read `signInWithIdp`'s answer.
pub fn parse_sign_in(status: u16, body: &str, now_ms: i64) -> Result<SignIn, AuthError> {
    if !(200..300).contains(&status) {
        let code = firebase_code(status, body);
        return Err(match code.as_str() {
            // A disabled user, or sign-ups closed to new accounts: a policy
            // refusal of this account.
            "USER_DISABLED" | "ADMIN_ONLY_OPERATION" => AuthError::NotAllowed,
            _ => AuthError::Refused {
                by: Service::Firebase,
                code,
            },
        });
    }
    let r: SignInReply = serde_json::from_str(body).map_err(|_| AuthError::BadReply)?;
    let expires_in = seconds(&r.expires_in).ok_or(AuthError::BadReply)?;
    if r.local_id.is_empty() || r.id_token.is_empty() || r.refresh_token.is_empty() {
        return Err(AuthError::BadReply);
    }
    Ok(SignIn {
        uid: r.local_id,
        email: r.email,
        id_token: IdToken::new(r.id_token, expires_in, now_ms),
        refresh_token: r.refresh_token,
    })
}

#[derive(Deserialize)]
struct RefreshReply {
    id_token: String,
    refresh_token: String,
    expires_in: String,
}

/// Read the secure token service's answer.
pub fn parse_refresh(status: u16, body: &str, now_ms: i64) -> Result<Refreshed, AuthError> {
    if !(200..300).contains(&status) {
        let code = firebase_code(status, body);
        return Err(match code.as_str() {
            // The refresh token is dead for good; anything else (a 5xx, a
            // quota) may pass, so the sign-in is kept.
            "TOKEN_EXPIRED" | "USER_DISABLED" | "USER_NOT_FOUND" | "INVALID_REFRESH_TOKEN" => {
                AuthError::SessionEnded
            }
            _ => AuthError::Refused {
                by: Service::Firebase,
                code,
            },
        });
    }
    let r: RefreshReply = serde_json::from_str(body).map_err(|_| AuthError::BadReply)?;
    let expires_in = seconds(&r.expires_in).ok_or(AuthError::BadReply)?;
    if r.id_token.is_empty() || r.refresh_token.is_empty() {
        return Err(AuthError::BadReply);
    }
    Ok(Refreshed {
        id_token: IdToken::new(r.id_token, expires_in, now_ms),
        refresh_token: r.refresh_token,
    })
}

/// Sign in to Firebase with a Google ID token.
pub async fn sign_in_with_google(
    http: &reqwest::Client,
    cfg: &ProjectConfig,
    google_id_token: &str,
    now_ms: impl Fn() -> i64,
) -> Result<SignIn, AuthError> {
    let (url, body) = sign_in_request(cfg, google_id_token);
    let res = http
        .post(url)
        .json(&body)
        .send()
        .await
        .map_err(|_| AuthError::Network)?;
    let status = res.status().as_u16();
    let text = res.text().await.map_err(|_| AuthError::Network)?;
    parse_sign_in(status, &text, now_ms())
}

/// A fresh ID token for a refresh token.
pub async fn refresh(
    http: &reqwest::Client,
    cfg: &ProjectConfig,
    refresh_token: &str,
    now_ms: impl Fn() -> i64,
) -> Result<Refreshed, AuthError> {
    let (url, form) = refresh_request(cfg, refresh_token);
    let res = http
        .post(url)
        .form(&form)
        .send()
        .await
        .map_err(|_| AuthError::Network)?;
    let status = res.status().as_u16();
    let text = res.text().await.map_err(|_| AuthError::Network)?;
    parse_refresh(status, &text, now_ms())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::config::{from_values, ConfigSource};

    fn cfg() -> ProjectConfig {
        from_values(
            ConfigSource::BuiltIn,
            Some("proj"),
            Some("KEY1"),
            None,
            Some("cid"),
            Some("sec"),
        )
        .unwrap()
    }

    #[test]
    fn the_sign_in_request_carries_the_google_token_and_the_key() {
        let (url, body) = sign_in_request(&cfg(), "g.tok-en_1");
        assert_eq!(url.host_str(), Some("identitytoolkit.googleapis.com"));
        assert_eq!(url.path(), "/v1/accounts:signInWithIdp");
        assert_eq!(url.query(), Some("key=KEY1"));
        assert_eq!(
            body["postBody"],
            "id_token=g.tok-en_1&providerId=google.com"
        );
        assert_eq!(body["requestUri"], "http://localhost");
        assert_eq!(body["returnSecureToken"], true);
    }

    #[test]
    fn a_sign_in_reply_is_read() {
        let body = r#"{"kind":"identitytoolkit#VerifyAssertionResponse","localId":"uid1",
            "email":"a@b.c","idToken":"fid","refreshToken":"fref","expiresIn":"3600"}"#;
        let s = parse_sign_in(200, body, 1_000).unwrap();
        assert_eq!(s.uid, "uid1");
        assert_eq!(s.email, "a@b.c");
        assert_eq!(s.refresh_token, "fref");
        assert_eq!(s.id_token.token, "fid");
        assert_eq!(s.id_token.expires_at_ms, 1_000 + 3_600_000);
    }

    #[test]
    fn sign_in_refusals_are_sorted() {
        let err = |msg: &str| {
            parse_sign_in(
                400,
                &format!(r#"{{"error":{{"code":400,"message":"{msg}"}}}}"#),
                0,
            )
            .err()
            .unwrap()
        };
        assert_eq!(err("USER_DISABLED"), AuthError::NotAllowed);
        assert_eq!(err("ADMIN_ONLY_OPERATION"), AuthError::NotAllowed);
        assert_eq!(
            err("INVALID_IDP_RESPONSE : bad token for a@b.c"),
            AuthError::Refused {
                by: Service::Firebase,
                code: "INVALID_IDP_RESPONSE".into()
            }
        );
        assert!(matches!(
            parse_sign_in(503, "oops", 0),
            Err(AuthError::Refused { code, .. }) if code == "HTTP 503"
        ));
        assert!(matches!(
            parse_sign_in(200, r#"{"localId":"u"}"#, 0),
            Err(AuthError::BadReply)
        ));
    }

    #[test]
    fn the_refresh_request_is_a_form_with_the_key() {
        let (url, form) = refresh_request(&cfg(), "fref");
        assert_eq!(
            url.as_str(),
            "https://securetoken.googleapis.com/v1/token?key=KEY1"
        );
        assert_eq!(
            form,
            vec![
                ("grant_type", "refresh_token".to_string()),
                ("refresh_token", "fref".to_string())
            ]
        );
    }

    #[test]
    fn a_refresh_reply_is_read_and_dead_tokens_end_the_sign_in() {
        let body = r#"{"expires_in":"3600","token_type":"Bearer","refresh_token":"r2",
            "id_token":"i2","user_id":"uid1","project_id":"1"}"#;
        let r = parse_refresh(200, body, 5).unwrap();
        assert_eq!(
            (r.id_token.token.as_str(), r.refresh_token.as_str()),
            ("i2", "r2")
        );
        assert_eq!(r.id_token.expires_at_ms, 5 + 3_600_000);
        for msg in ["TOKEN_EXPIRED", "USER_NOT_FOUND", "INVALID_REFRESH_TOKEN"] {
            let body = format!(r#"{{"error":{{"code":400,"message":"{msg}"}}}}"#);
            assert!(matches!(
                parse_refresh(400, &body, 0),
                Err(AuthError::SessionEnded)
            ));
        }
        assert!(matches!(
            parse_refresh(500, "", 0),
            Err(AuthError::Refused { .. })
        ));
    }

    #[test]
    fn a_token_is_refreshed_before_it_expires() {
        let t = IdToken::new("t".into(), 3600, 0);
        assert!(t.usable(0));
        assert!(t.usable(3_600_000 - REFRESH_MARGIN_MS - 1));
        assert!(!t.usable(3_600_000 - REFRESH_MARGIN_MS));
        assert!(!t.usable(3_600_000));
    }

    #[test]
    fn the_password_request_carries_the_email_and_the_key_and_nothing_else() {
        let (url, body) = password_request(&cfg(), " walker@example.com ", "pa ss");
        assert_eq!(url.path(), "/v1/accounts:signInWithPassword");
        assert_eq!(url.query(), Some("key=KEY1"));
        assert_eq!(body["email"], "walker@example.com");
        assert_eq!(body["password"], "pa ss", "sent as typed");
        assert_eq!(body["returnSecureToken"], true);
        assert_eq!(body.as_object().unwrap().len(), 3);
    }

    #[test]
    fn password_refusals_get_their_own_sentences() {
        let err = |msg: &str| {
            parse_password_sign_in(
                400,
                &format!(r#"{{"error":{{"code":400,"message":"{msg}"}}}}"#),
                0,
            )
            .err()
            .unwrap()
        };
        for msg in [
            "EMAIL_NOT_FOUND",
            "INVALID_PASSWORD",
            "INVALID_LOGIN_CREDENTIALS",
        ] {
            assert_eq!(err(msg), AuthError::WrongPassword);
        }
        assert_eq!(err("PASSWORD_LOGIN_DISABLED"), AuthError::PasswordSignInOff);
        assert_eq!(err("OPERATION_NOT_ALLOWED"), AuthError::PasswordSignInOff);
        assert_eq!(
            err("TOO_MANY_ATTEMPTS_TRY_LATER : Access disabled"),
            AuthError::TooManyAttempts
        );
        assert_eq!(err("USER_DISABLED"), AuthError::AccountDisabled);
        assert_eq!(
            AuthError::WrongPassword.sentence(),
            "Firebase did not take the email or password."
        );
        let body = r#"{"localId":"u9","email":"a@b.c","idToken":"i","refreshToken":"r","expiresIn":"3600"}"#;
        let s = parse_password_sign_in(200, body, 0).unwrap();
        assert_eq!((s.uid.as_str(), s.refresh_token.as_str()), ("u9", "r"));
    }
}
