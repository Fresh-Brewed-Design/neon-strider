//! Strava's OAuth, the parts with no I/O that the desktop (`strava/auth.rs`)
//! and the phone (`pocket_strava.rs`) share: the stored token set, the
//! `state` each Connect sends and the check of Strava's redirect against it,
//! the token endpoint's form and reply, and an upload's `external_id`.
//!
//! Tokens, the client secret, the OAuth code and its `state` are never
//! logged. [`Auth`], [`Callback`] and [`TokenReply`] deliberately do not
//! implement `Debug`, so they cannot end up in a log line by accident.

use crate::strava_plan as plan;
use serde::{Deserialize, Serialize};
use url::Url;

pub const AUTHORIZE_URL: &str = "https://www.strava.com/oauth/authorize";
/// Strava's authorize page for a phone: it opens the Strava app when it is
/// installed, and the web page otherwise.
pub const MOBILE_AUTHORIZE_URL: &str = "https://www.strava.com/oauth/mobile/authorize";
pub const TOKEN_URL: &str = "https://www.strava.com/oauth/token";
pub const DEAUTHORIZE_URL: &str = "https://www.strava.com/oauth/deauthorize";

/// The stored token set.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Auth {
    pub access_token: String,
    pub refresh_token: String,
    /// Epoch seconds.
    pub expires_at: i64,
    #[serde(default)]
    pub athlete_name: Option<String>,
    /// Permissions Strava granted (comma separated). Absent on logins made
    /// before it was stored; those are treated as holding only the old ones.
    #[serde(default)]
    pub scope: Option<String>,
}

impl Auth {
    /// A stored login, when it holds both tokens.
    pub fn from_stored(raw: &str) -> Option<Auth> {
        serde_json::from_str::<Auth>(raw)
            .ok()
            .filter(|a| !a.access_token.is_empty() && !a.refresh_token.is_empty())
    }
}

/// What Strava's redirect brought back.
pub struct Callback {
    pub code: String,
    pub scope: Option<String>,
}

/// What a redirect means for the Connect waiting on it.
pub enum CallbackOutcome {
    /// Strava's redirect for this attempt, with a code.
    Accepted(Callback),
    /// Strava's redirect for this attempt, after the user declined.
    Denied,
    /// Not this attempt's redirect (wrong or missing `state`, or no code): keep waiting.
    Ignored,
}

/// A fresh random `state` for one Connect (122 random bits from the OS).
pub fn new_state() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Equal without stopping at the first differing byte.
pub fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |diff, (x, y)| diff | (x ^ y))
            == 0
}

/// Read a redirect against the `state` this attempt sent. Only a matching
/// `state` can end the attempt; anything else is ignored.
pub fn classify_callback(url: &Url, expected_state: &str) -> CallbackOutcome {
    let param = |name: &str| {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    match param("state") {
        Some(state) if same_secret(&state, expected_state) => {}
        _ => return CallbackOutcome::Ignored,
    }
    if let Some(code) = param("code").filter(|c| !c.is_empty()) {
        return CallbackOutcome::Accepted(Callback {
            code,
            scope: param("scope"),
        });
    }
    if param("error").as_deref() == Some("access_denied") {
        return CallbackOutcome::Denied;
    }
    CallbackOutcome::Ignored
}

/// The authorize page's address for one Connect.
pub fn authorize_url(
    base: &str,
    client_id: &str,
    redirect_uri: &str,
    state: &str,
) -> Result<Url, String> {
    Url::parse_with_params(
        base,
        &[
            ("client_id", client_id),
            ("redirect_uri", redirect_uri),
            ("response_type", "code"),
            ("approval_prompt", "auto"),
            ("scope", plan::REQUESTED_SCOPE),
            ("state", state),
        ],
    )
    .map_err(|e| e.to_string())
}

/// The scopes a redirect granted, or why they can't upload. No scope on the
/// redirect means nothing was unticked.
pub fn granted_scope(cb: &Callback) -> Result<String, String> {
    if !plan::scope_allows_upload(cb.scope.as_deref()) {
        return Err(
            "Strava needs permission to upload activities. Connect again and keep the upload permission ticked."
                .to_string(),
        );
    }
    Ok(cb
        .scope
        .clone()
        .unwrap_or_else(|| plan::REQUESTED_SCOPE.to_string()))
}

/// The token endpoint's form for a code.
pub fn code_form<'a>(
    client_id: &'a str,
    client_secret: &'a str,
    code: &'a str,
) -> [(&'static str, &'a str); 4] {
    [
        ("client_id", client_id),
        ("client_secret", client_secret),
        ("code", code),
        ("grant_type", "authorization_code"),
    ]
}

/// The token endpoint's form for a refresh.
pub fn refresh_form<'a>(
    client_id: &'a str,
    client_secret: &'a str,
    refresh_token: &'a str,
) -> [(&'static str, &'a str); 4] {
    [
        ("client_id", client_id),
        ("client_secret", client_secret),
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
    ]
}

/// The token endpoint's reply.
#[derive(Deserialize)]
pub struct TokenReply {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
    #[serde(default)]
    pub athlete: Option<AthleteReply>,
}

#[derive(Deserialize)]
pub struct AthleteReply {
    pub firstname: Option<String>,
    pub lastname: Option<String>,
}

impl TokenReply {
    /// A first login's token set; the athlete's name comes with it.
    pub fn into_login(self) -> Auth {
        let athlete_name = self
            .athlete
            .as_ref()
            .and_then(|a| plan::athlete_display_name(a.firstname.as_deref(), a.lastname.as_deref()));
        Auth {
            access_token: self.access_token,
            refresh_token: self.refresh_token,
            expires_at: self.expires_at,
            athlete_name,
            scope: None,
        }
    }

    /// A refreshed token set, keeping the old one's name and scopes.
    pub fn into_refreshed(self, old: &Auth) -> Auth {
        Auth {
            access_token: self.access_token,
            refresh_token: self.refresh_token,
            expires_at: self.expires_at,
            athlete_name: old.athlete_name.clone(),
            scope: old.scope.clone(),
        }
    }
}

/// Strava's `external_id` for an upload from the PC: stable for the same
/// sessions, so a repeated upload is recognised as a duplicate.
pub fn external_id(ids: &[i64]) -> String {
    let joined: Vec<String> = ids.iter().map(i64::to_string).collect();
    format!("neon-strider-{}", joined.join("-"))
}

/// The phone's `external_id`: its walks' cloud ids, so it never meets a PC
/// walk's numbers.
pub fn phone_external_id(cloud_ids: &[String]) -> String {
    format!("neon-strider-phone-{}", cloud_ids.join("-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: &str = "0123456789abcdef0123456789abcdef";

    fn classify(query: &str) -> CallbackOutcome {
        let url = Url::parse(&format!("http://127.0.0.1:18392/callback?{}", query)).unwrap();
        classify_callback(&url, STATE)
    }

    #[test]
    fn a_matching_state_with_a_code_is_accepted() {
        let CallbackOutcome::Accepted(cb) =
            classify(&format!("state={STATE}&code=abc&scope=read,activity:write"))
        else {
            panic!("expected the callback to be accepted");
        };
        assert_eq!(cb.code, "abc");
        assert_eq!(cb.scope.as_deref(), Some("read,activity:write"));
    }

    #[test]
    fn a_code_without_the_right_state_is_ignored() {
        for query in [
            "code=abc".to_string(),
            "state=&code=abc".to_string(),
            "state=wrong&code=abc".to_string(),
            format!("state={}&code=abc", &STATE[..STATE.len() - 1]),
            format!("state={STATE}0&code=abc"),
        ] {
            assert!(
                matches!(classify(&query), CallbackOutcome::Ignored),
                "{query}"
            );
        }
    }

    #[test]
    fn a_matching_state_with_no_code_keeps_waiting() {
        for query in [
            format!("state={STATE}"),
            format!("state={STATE}&code="),
            format!("state={STATE}&error=server_error"),
        ] {
            assert!(
                matches!(classify(&query), CallbackOutcome::Ignored),
                "{query}"
            );
        }
    }

    #[test]
    fn only_a_matching_state_can_report_a_denial() {
        assert!(matches!(
            classify(&format!("state={STATE}&error=access_denied")),
            CallbackOutcome::Denied
        ));
        assert!(matches!(
            classify("state=wrong&error=access_denied"),
            CallbackOutcome::Ignored
        ));
        assert!(matches!(
            classify("error=access_denied"),
            CallbackOutcome::Ignored
        ));
    }

    #[test]
    fn a_custom_scheme_redirect_is_read_the_same_way() {
        let url = Url::parse(&format!(
            "neonstrider://localhost/strava?state={STATE}&code=xyz&scope=read,activity:write"
        ))
        .unwrap();
        assert!(matches!(
            classify_callback(&url, STATE),
            CallbackOutcome::Accepted(_)
        ));
    }

    #[test]
    fn each_connect_gets_a_fresh_state() {
        let (a, b) = (new_state(), new_state());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }

    #[test]
    fn the_upload_permission_must_be_granted() {
        let cb = |scope: Option<&str>| Callback {
            code: "c".into(),
            scope: scope.map(str::to_string),
        };
        assert!(granted_scope(&cb(Some("read"))).is_err());
        assert_eq!(
            granted_scope(&cb(Some("read,activity:write"))).unwrap(),
            "read,activity:write"
        );
        assert_eq!(granted_scope(&cb(None)).unwrap(), plan::REQUESTED_SCOPE);
    }

    #[test]
    fn a_stored_login_needs_both_tokens() {
        assert!(Auth::from_stored(
            r#"{"accessToken":"a","refreshToken":"r","expiresAt":1}"#
        )
        .is_some());
        assert!(Auth::from_stored(r#"{"accessToken":"","refreshToken":"r","expiresAt":1}"#).is_none());
        assert!(Auth::from_stored("not json").is_none());
    }

    #[test]
    fn external_ids_never_meet() {
        assert_eq!(external_id(&[7]), "neon-strider-7");
        assert_eq!(external_id(&[3, 4, 9]), "neon-strider-3-4-9");
        assert_eq!(
            phone_external_id(&["a1".into(), "b2".into()]),
            "neon-strider-phone-a1-b2"
        );
    }
}
