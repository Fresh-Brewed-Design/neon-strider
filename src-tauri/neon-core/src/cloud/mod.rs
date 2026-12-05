//! DATA_HAVEN's cloud account, the parts the desktop app and the phone share
//! (#567): which Firebase project to use (`config`), the Firebase Auth REST
//! calls that turn a Google ID token or an email and password into a
//! Firebase sign-in and keep its ID token fresh (`firebase`), the Firestore
//! documents a walk becomes with the REST reads and commits (`firestore`,
//! #552), the outbox of walks waiting to reach the cloud (`outbox`, #552;
//! the phone's walks too, #559), and what a walk pulled from the cloud does
//! to the database (`pull`, #554), and the two-way sync of programs and
//! other small items (`items`, `programs`, #553; the phone's programs too,
//! #560).
//!
//! Nothing here touches Tauri, a window, an OS API or a credential store:
//! the desktop's `data_haven.rs` opens the browser for Google's sign-in and
//! keeps the refresh token in the OS credential store, and the phone gets its
//! Google ID token from Android's Credential Manager and keeps the refresh
//! token in Android Keystore-backed storage. The request builders and reply
//! parsers are pure, so the tests need no network. The desktop-only parts
//! (the browser sign-in's PKCE and Google OAuth, TEST, the settings sync)
//! stay in the desktop crate's `cloud/`.
//!
//! The HTTP client's TLS is the app's choice, not this crate's: the desktop
//! builds reqwest with native TLS, and the Android library hands
//! [`http_client_with`] a rustls configuration (`ffi.rs`).
//!
//! Tokens, codes and the account's email are never logged and never put in an
//! error sentence. The types that hold a token do not implement `Debug`.

pub mod config;
pub mod firebase;
pub mod firestore;
pub mod items;
pub mod outbox;
pub mod programs;
pub mod pull;
pub mod treadmills;

use std::time::Duration;

/// Google and Firebase answer in well under a second; 20 s covers a slow
/// network without leaving a sign-in step hanging for good.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// A device name is at most this many characters: it fits one line of the
/// dashboard at 760 px, and matches the program name limit in the Firestore
/// rules, so the same field can carry it later.
pub const MAX_DEVICE_NAME_CHARS: usize = 40;

/// The HTTP client for every cloud call, with the TLS the app's reqwest
/// features pick (native TLS on the desktop).
pub fn http_client() -> reqwest::Client {
    http_client_with(reqwest::Client::builder())
}

/// The HTTP client from a builder the app has set up (the phone's rustls).
pub fn http_client_with(builder: reqwest::ClientBuilder) -> reqwest::Client {
    builder.timeout(REQUEST_TIMEOUT).build().unwrap_or_default()
}

/// The stored sign-in: only the Firebase refresh token, with the account's
/// uid and email and the project it belongs to. Kept in the OS credential
/// store on the desktop and in Android Keystore-backed storage on the phone.
/// Not `Debug`, so it cannot reach a log line.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Login {
    pub refresh_token: String,
    pub uid: String,
    pub email: String,
    /// The project it belongs to: a sign-in for another project (after a
    /// change of build, or #568's own project) is not used.
    pub project_id: String,
}

/// Why a sign-in or a token refresh did not work. Each one has a sentence for
/// the dashboard (`sentence`), which never holds a token, a code or the email.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// The account may not use the project: Google or Firebase refused it as
    /// a policy (an account the consent screen does not allow, a disabled
    /// user, sign-ups closed).
    NotAllowed,
    /// The sign-in was cancelled on Google's page.
    Cancelled,
    /// No answer from the browser in time.
    TimedOut,
    /// The stored sign-in no longer works (revoked, expired, user deleted).
    SessionEnded,
    /// Google or Firebase refused the request; the short error code they sent.
    Refused { by: Service, code: String },
    /// The request never got an answer.
    Network,
    /// An answer came back that could not be read.
    BadReply,
    /// Email and password sign-in (#568): Firebase did not take them.
    WrongPassword,
    /// Email/Password is not switched on in the project.
    PasswordSignInOff,
    /// Firebase paused sign-in for the account after too many tries.
    TooManyAttempts,
    /// The project's owner switched the account off.
    AccountDisabled,
}

/// Who answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Google,
    Firebase,
}

impl AuthError {
    /// The sentence the dashboard shows.
    pub fn sentence(&self) -> String {
        match self {
            AuthError::NotAllowed => {
                "Google refused the account. The built-in cloud project is private.".to_string()
            }
            AuthError::Cancelled => "Google sign-in was cancelled.".to_string(),
            AuthError::TimedOut => "Google sent no answer within 5 minutes.".to_string(),
            AuthError::SessionEnded => {
                "DATA_HAVEN signed out because Firebase ended the sign-in.".to_string()
            }
            AuthError::Refused { by, code } => {
                let who = match by {
                    Service::Google => "Google",
                    Service::Firebase => "Firebase",
                };
                format!("{who} refused the sign-in ({code}).")
            }
            AuthError::Network => {
                "Could not reach Google. Check your internet connection.".to_string()
            }
            AuthError::BadReply => {
                "Google or Firebase sent a reply Neon Strider could not read.".to_string()
            }
            AuthError::WrongPassword => "Firebase did not take the email or password.".to_string(),
            AuthError::PasswordSignInOff => {
                "Email/Password sign-in is off in the Firebase project.".to_string()
            }
            AuthError::TooManyAttempts => {
                "Firebase paused sign-in after too many tries, so wait a few minutes.".to_string()
            }
            AuthError::AccountDisabled => "Firebase switched the account off.".to_string(),
        }
    }

    /// The account is not allowed on the project.
    pub fn not_allowed(&self) -> bool {
        matches!(self, AuthError::NotAllowed)
    }
}

/// An error code from a reply, cut to the letters, digits and `_` such codes
/// use, so no text from the reply (which might echo something personal) gets
/// into a sentence.
pub fn error_code(raw: &str) -> String {
    let code: String = raw
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(40)
        .collect();
    if code.is_empty() {
        "no code".to_string()
    } else {
        code
    }
}

/// Clean up a device name the user typed: trimmed, inner runs of spaces and
/// control characters collapsed, 1 to `MAX_DEVICE_NAME_CHARS` characters.
pub fn device_name(raw: &str) -> Result<String, String> {
    let name = raw
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let chars = name.chars().count();
    if chars == 0 || chars > MAX_DEVICE_NAME_CHARS {
        return Err(format!(
            "Device names take 1 to {MAX_DEVICE_NAME_CHARS} characters."
        ));
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_codes_keep_only_the_code() {
        assert_eq!(
            error_code("INVALID_IDP_RESPONSE : the token was bad"),
            "INVALID_IDP_RESPONSE"
        );
        assert_eq!(error_code("invalid_grant"), "invalid_grant");
        assert_eq!(error_code(" someone@example.com"), "someone");
        assert_eq!(error_code(""), "no code");
        assert_eq!(error_code(&"A".repeat(90)).len(), 40);
    }

    #[test]
    fn no_sentence_carries_reply_text() {
        let e = AuthError::Refused {
            by: Service::Firebase,
            code: error_code("USER_DISABLED : a@b.c"),
        };
        assert_eq!(
            e.sentence(),
            "Firebase refused the sign-in (USER_DISABLED)."
        );
        assert!(AuthError::NotAllowed.not_allowed());
        assert!(!AuthError::Cancelled.not_allowed());
    }

    #[test]
    fn device_names_are_tidied_and_bounded() {
        assert_eq!(device_name("  Desk   PC\t2 ").unwrap(), "Desk PC 2");
        assert!(device_name("   ").is_err());
        assert!(device_name(&"x".repeat(MAX_DEVICE_NAME_CHARS)).is_ok());
        assert!(device_name(&"x".repeat(MAX_DEVICE_NAME_CHARS + 1)).is_err());
    }
}
