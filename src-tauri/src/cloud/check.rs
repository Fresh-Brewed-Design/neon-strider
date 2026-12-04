//! TEST for a project the user brings (#568): is it reachable, is
//! Email/Password sign-in on, does the Firestore database exist, and are the
//! rules Neon Strider's (the user's own document readable, someone else's
//! refused). Each answer maps to one plain sentence (`ProjectCheck`), pure, so the
//! tests need no network; `run` sends the three requests.
//!
//! No account is created and nothing is written. The sign-in probe uses an
//! address on the reserved `.invalid` domain with a throwaway password, so
//! Firebase answers about the provider without touching any real account.

use super::config::OwnProject;
use super::firestore::Transport;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// What one check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum ProjectCheckState {
    Ok,
    Failed,
    /// Not checked: an earlier check failed, or it needs a sign-in.
    Skipped,
}

/// One line of TEST's result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct ProjectCheck {
    pub state: ProjectCheckState,
    /// One plain sentence.
    pub sentence: String,
}

fn ok(s: &str) -> ProjectCheck {
    ProjectCheck {
        state: ProjectCheckState::Ok,
        sentence: s.to_string(),
    }
}

fn failed(s: &str) -> ProjectCheck {
    ProjectCheck {
        state: ProjectCheckState::Failed,
        sentence: s.to_string(),
    }
}

fn skipped(s: &str) -> ProjectCheck {
    ProjectCheck {
        state: ProjectCheckState::Skipped,
        sentence: s.to_string(),
    }
}

/// An address no account can have: `.invalid` is reserved (RFC 2606).
const PROBE_EMAIL: &str = "neon-strider-test@example.invalid";
const PROBE_PASSWORD: &str = "not-a-real-password";
/// A document id no Firebase uid takes (uids have no hyphen run like this),
/// for "someone else's data".
const OTHER_UID: &str = "neon-strider-test-other-user";

const SIGN_IN_URL: &str = "https://identitytoolkit.googleapis.com/v1/accounts:signInWithPassword";

/// The error code a Google API reply names: Identity Toolkit's `message`
/// (`EMAIL_NOT_FOUND`), or the reason in its details (`API_KEY_INVALID`),
/// or its `status`.
fn codes(body: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    let e = &v["error"];
    let mut out = Vec::new();
    if let Some(m) = e["message"].as_str() {
        out.push(super::error_code(m));
        out.push(m.to_string());
    }
    if let Some(s) = e["status"].as_str() {
        out.push(s.to_string());
    }
    for d in e["details"].as_array().into_iter().flatten() {
        if let Some(r) = d["reason"].as_str() {
            out.push(r.to_string());
        }
    }
    out
}

fn has(codes: &[String], code: &str) -> bool {
    codes.iter().any(|c| c.contains(code))
}

/// The sign-in probe's answer: (reachable, Email/Password on).
pub fn reach_and_password(answer: Result<(u16, String), ()>) -> (ProjectCheck, ProjectCheck) {
    let not_checked = skipped("Email/Password sign-in was not checked.");
    let Ok((status, body)) = answer else {
        return (
            failed("Firebase could not be reached, so check your internet connection."),
            not_checked,
        );
    };
    let c = codes(&body);
    let reached = ok("The project answers.");
    if has(&c, "API_KEY_INVALID") || has(&c, "API key not valid") {
        return (failed("Firebase refused the apiKey."), not_checked);
    }
    if has(&c, "API_KEY_SERVICE_BLOCKED") || has(&c, "SERVICE_DISABLED") {
        return (
            failed("The apiKey may not call Firebase Authentication."),
            not_checked,
        );
    }
    if has(&c, "CONFIGURATION_NOT_FOUND") {
        return (
            reached,
            failed("Authentication is not set up in the project yet."),
        );
    }
    if has(&c, "PASSWORD_LOGIN_DISABLED") || has(&c, "OPERATION_NOT_ALLOWED") {
        return (reached, failed("Email/Password sign-in is off."));
    }
    if has(&c, "EMAIL_NOT_FOUND")
        || has(&c, "INVALID_LOGIN_CREDENTIALS")
        || has(&c, "INVALID_PASSWORD")
        || has(&c, "INVALID_EMAIL")
    {
        return (reached, ok("Email/Password sign-in is on."));
    }
    if (500..600).contains(&status) {
        return (
            failed(&format!("Firebase failed on its side (HTTP {status}).")),
            not_checked,
        );
    }
    (
        reached,
        failed(&format!(
            "Firebase sent an answer Neon Strider does not know (HTTP {status})."
        )),
    )
}

/// A read of someone else's document: (database exists, others refused).
pub fn database_and_others(answer: Result<(u16, String), ()>) -> (ProjectCheck, ProjectCheck) {
    let not_checked = skipped("The rules were not checked.");
    let Ok((status, body)) = answer else {
        return (
            failed("Firestore could not be reached, so check your internet connection."),
            not_checked,
        );
    };
    let c = codes(&body);
    let exists = ok("The Firestore database exists.");
    let open = failed("The rules let anyone read the database, so paste Neon Strider's rules.");
    match status {
        403 if has(&c, "SERVICE_DISABLED") || has(&c, "API_KEY_SERVICE_BLOCKED") => (
            failed("The Cloud Firestore API is off for the project or the apiKey."),
            not_checked,
        ),
        403 => (exists, ok("Someone else's data is refused.")),
        404 if has(&c, "database") && has(&c, "does not exist") => (
            failed("The Firestore database does not exist yet."),
            not_checked,
        ),
        // The document was missing or read: the rules allowed the read.
        200 | 404 => (exists, open),
        400 if has(&c, "API_KEY_INVALID") => (failed("Firebase refused the apiKey."), not_checked),
        s => (
            failed(&format!(
                "Firestore sent an answer Neon Strider does not know (HTTP {s})."
            )),
            not_checked,
        ),
    }
}

/// A signed-in read of the user's own document (none: not signed in to
/// this project).
pub fn own_data(answer: Option<Result<(u16, String), ()>>) -> ProjectCheck {
    match answer {
        None => skipped("Sign in to check that your own data is readable."),
        Some(Err(())) => {
            failed("Firestore could not be reached, so check your internet connection.")
        }
        Some(Ok((200 | 404, _))) => ok("Your own data is readable."),
        Some(Ok((403, _))) => {
            failed("The rules refuse your own data, so paste Neon Strider's rules.")
        }
        Some(Ok((s, _))) => failed(&format!(
            "Firestore sent an answer Neon Strider does not know (HTTP {s})."
        )),
    }
}

fn doc_url(p: &OwnProject, uid: &str) -> String {
    format!(
        "https://firestore.googleapis.com/v1/projects/{}/databases/{}/documents/users/{}",
        p.project_id, p.database_id, uid
    )
}

/// Run TEST. `signed_in` is the uid and ID token of a sign-in to this
/// project, for the own-data check and to read someone else's as a user.
pub async fn run(
    transport: &impl Transport,
    p: &OwnProject,
    signed_in: Option<(&str, &str)>,
) -> Vec<ProjectCheck> {
    let url = format!("{SIGN_IN_URL}?key={}", p.api_key);
    let probe = json!({
        "email": PROBE_EMAIL,
        "password": PROBE_PASSWORD,
        "returnSecureToken": false,
    });
    let (reach, password) = reach_and_password(transport.post(&url, "", &probe).await);
    if reach.state != ProjectCheckState::Ok {
        return vec![
            reach,
            password,
            skipped("The Firestore database was not checked."),
            skipped("The rules were not checked."),
        ];
    }
    let token = signed_in.map_or("", |(_, t)| t);
    let (database, others) =
        database_and_others(transport.get(&doc_url(p, OTHER_UID), token).await);
    let own = if database.state == ProjectCheckState::Ok {
        match signed_in {
            Some((uid, token)) => own_data(Some(transport.get(&doc_url(p, uid), token).await)),
            None => own_data(None),
        }
    } else {
        skipped("Your own data was not checked.")
    };
    vec![reach, password, database, others, own]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::firestore::test_support::FakeFirestore;

    fn err(message: &str) -> Result<(u16, String), ()> {
        Ok((
            400,
            format!(r#"{{"error":{{"code":400,"message":"{message}"}}}}"#),
        ))
    }

    fn project() -> OwnProject {
        OwnProject {
            project_id: "my-walks-1234".into(),
            api_key: "AIzaSyA1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q".into(),
            app_id: "1:1:web:ab".into(),
            database_id: "(default)".into(),
        }
    }

    #[test]
    fn the_sign_in_probe_maps_to_reach_and_password() {
        let (r, p) = reach_and_password(err("EMAIL_NOT_FOUND"));
        assert_eq!(
            (r.state, p.state),
            (ProjectCheckState::Ok, ProjectCheckState::Ok)
        );
        assert_eq!(p.sentence, "Email/Password sign-in is on.");
        let (_, p) = reach_and_password(err("INVALID_LOGIN_CREDENTIALS"));
        assert_eq!(p.state, ProjectCheckState::Ok);
        let (r, p) = reach_and_password(err("PASSWORD_LOGIN_DISABLED"));
        assert_eq!(r.state, ProjectCheckState::Ok);
        assert_eq!(p, failed("Email/Password sign-in is off."));
        let (_, p) = reach_and_password(err("CONFIGURATION_NOT_FOUND"));
        assert_eq!(
            p,
            failed("Authentication is not set up in the project yet.")
        );
        let bad_key = r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT","details":[{"reason":"API_KEY_INVALID"}]}}"#;
        let (r, p) = reach_and_password(Ok((400, bad_key.into())));
        assert_eq!(r, failed("Firebase refused the apiKey."));
        assert_eq!(p.state, ProjectCheckState::Skipped);
        let (r, _) = reach_and_password(Err(()));
        assert_eq!(r.state, ProjectCheckState::Failed);
        let (r, _) = reach_and_password(Ok((503, String::new())));
        assert_eq!(r, failed("Firebase failed on its side (HTTP 503)."));
    }

    #[test]
    fn a_read_of_someone_elses_data_maps_to_database_and_rules() {
        let denied = r#"{"error":{"code":403,"message":"Missing or insufficient permissions.","status":"PERMISSION_DENIED"}}"#;
        let (d, o) = database_and_others(Ok((403, denied.into())));
        assert_eq!(d, ok("The Firestore database exists."));
        assert_eq!(o, ok("Someone else's data is refused."));
        let missing = r#"{"error":{"code":404,"message":"The database (default) does not exist for project my-walks-1234","status":"NOT_FOUND"}}"#;
        let (d, o) = database_and_others(Ok((404, missing.into())));
        assert_eq!(d, failed("The Firestore database does not exist yet."));
        assert_eq!(o.state, ProjectCheckState::Skipped);
        // Test mode rules: the read goes through.
        let doc_missing = r#"{"error":{"code":404,"message":"Document \"projects/x/databases/(default)/documents/users/y\" not found.","status":"NOT_FOUND"}}"#;
        let (d, o) = database_and_others(Ok((404, doc_missing.into())));
        assert_eq!(d.state, ProjectCheckState::Ok);
        assert_eq!(
            o,
            failed("The rules let anyone read the database, so paste Neon Strider's rules.")
        );
        let off = r#"{"error":{"code":403,"status":"PERMISSION_DENIED","details":[{"reason":"SERVICE_DISABLED"}]}}"#;
        let (d, _) = database_and_others(Ok((403, off.into())));
        assert_eq!(d.state, ProjectCheckState::Failed);
    }

    #[test]
    fn the_own_data_check_needs_a_sign_in() {
        assert_eq!(own_data(None).state, ProjectCheckState::Skipped);
        assert_eq!(
            own_data(Some(Ok((404, String::new())))),
            ok("Your own data is readable.")
        );
        assert_eq!(
            own_data(Some(Ok((403, String::new())))).state,
            ProjectCheckState::Failed
        );
    }

    #[test]
    fn every_sentence_is_one_sentence() {
        let all = [
            reach_and_password(err("EMAIL_NOT_FOUND")),
            reach_and_password(err("PASSWORD_LOGIN_DISABLED")),
            reach_and_password(Err(())),
            database_and_others(Ok((403, String::new()))),
            database_and_others(Ok((200, String::new()))),
        ];
        for (a, b) in all {
            for c in [a, b] {
                assert!(c.sentence.ends_with('.'), "{}", c.sentence);
                assert_eq!(c.sentence.matches(". ").count(), 0, "{}", c.sentence);
            }
        }
    }

    #[test]
    fn test_sends_no_token_unless_signed_in_and_writes_nothing() {
        let denied = r#"{"error":{"status":"PERMISSION_DENIED"}}"#;
        let fake = FakeFirestore::answering(vec![
            err("EMAIL_NOT_FOUND"),
            Ok((403, denied.into())),
            Ok((404, String::new())),
        ]);
        let checks = futures::executor::block_on(run(&fake, &project(), Some(("uid9", "tok"))));
        assert!(
            checks.iter().all(|c| c.state == ProjectCheckState::Ok),
            "{checks:?}"
        );
        let requests = fake.requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[0].1, "", "the probe carries no token");
        assert!(requests[0].0.contains("signInWithPassword?key=AIza"));
        assert!(requests[1]
            .0
            .ends_with("/users/neon-strider-test-other-user"));
        assert!(requests[2].0.ends_with("/users/uid9"));
        assert_eq!(requests[2].1, "tok");
        // Only reads after the probe: GETs carry no body.
        assert!(requests[1..].iter().all(|r| r.2.is_null()));
    }

    #[test]
    fn a_project_that_cannot_be_reached_skips_the_rest() {
        let fake = FakeFirestore::answering(vec![Err(())]);
        let checks = futures::executor::block_on(run(&fake, &project(), None));
        assert_eq!(checks.len(), 4);
        assert_eq!(checks[0].state, ProjectCheckState::Failed);
        assert!(checks[1..]
            .iter()
            .all(|c| c.state == ProjectCheckState::Skipped));
    }
}
