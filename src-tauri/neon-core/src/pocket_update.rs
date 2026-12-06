//! The phone's update check (#562): System -> Updates asks GitHub for the
//! newest release and, when it is newer than the installed APK, offers its
//! APK to download. Installing stays Android's (the browser's download, or
//! Obtainium): nothing here installs.

use crate::release::is_newer;
use serde::Deserialize;

/// GitHub's newest published release (no drafts or pre-releases).
pub const LATEST_API: &str =
    "https://api.github.com/repos/Fresh-Brewed-Design/neon-strider/releases/latest";

/// GitHub's API refuses requests without a User-Agent.
pub const USER_AGENT: &str = "neon-strider-phone-updater";

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// The newest release's version, without the `v`.
    pub version: String,
    /// Newer than the installed one.
    pub newer: bool,
    /// The release's APK (`neon-strider-<version>.apk`); None when the release has none.
    pub apk_url: Option<String>,
    /// The release page, for its notes.
    pub page_url: String,
    /// One line for under the button.
    pub line: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// The installed version as the APK names it: the mock's `-mock` and any
/// other suffix are dropped, so a debug build compares as its release.
fn installed_core(installed: &str) -> &str {
    installed.split(['-', '+']).next().unwrap_or(installed)
}

/// GitHub's `releases/latest` reply, against the `installed` version.
pub fn offer(json: &str, installed: &str) -> Result<Offer, String> {
    let r: Release =
        serde_json::from_str(json).map_err(|_| "GitHub's reply could not be read.".to_string())?;
    let version = r.tag_name.trim().trim_start_matches('v').to_string();
    let apk = format!("neon-strider-{version}.apk");
    let apk_url = r
        .assets
        .into_iter()
        .find(|a| a.name == apk)
        .map(|a| a.browser_download_url);
    let newer = is_newer(&version, installed_core(installed));
    let line = match (newer, &apk_url) {
        (true, Some(_)) => {
            format!("UPDATE READY // v{version}. Download it, then open it to install.")
        }
        (true, None) => format!("v{version} is out, but has no APK yet. Check again soon."),
        (false, _) => format!("Up to date: v{}.", installed_core(installed)),
    };
    Ok(Offer {
        version,
        newer,
        apk_url,
        page_url: r.html_url,
        line,
    })
}

/// Ask GitHub. Errors are one plain sentence.
pub async fn check(http: &reqwest::Client, installed: &str) -> Result<Offer, String> {
    let reply = http
        .get(LATEST_API)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "GitHub could not be reached. Check the connection.".to_string())?;
    if !reply.status().is_success() {
        return Err(format!(
            "GitHub did not answer the check ({}). Try again later.",
            reply.status().as_u16()
        ));
    }
    let body = reply
        .text()
        .await
        .map_err(|_| "GitHub's reply was cut off. Try again.".to_string())?;
    offer(&body, installed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, apk: Option<&str>) -> String {
        let assets = apk
            .map(|name| {
                format!(
                    r#"[{{"name":"latest.json","browser_download_url":"https://x/latest.json"}},
                        {{"name":"{name}","browser_download_url":"https://x/{name}"}}]"#
                )
            })
            .unwrap_or_else(|| "[]".to_string());
        format!(
            r#"{{"tag_name":"{tag}","html_url":"https://github.com/r/releases/tag/{tag}","assets":{assets},"body":"x"}}"#
        )
    }

    #[test]
    fn a_newer_release_offers_its_apk() {
        let o = offer(
            &release("v2.26.0", Some("neon-strider-2.26.0.apk")),
            "2.25.0",
        )
        .unwrap();
        assert!(o.newer);
        assert_eq!(o.version, "2.26.0");
        assert_eq!(
            o.apk_url.as_deref(),
            Some("https://x/neon-strider-2.26.0.apk")
        );
        assert_eq!(o.page_url, "https://github.com/r/releases/tag/v2.26.0");
        assert_eq!(
            o.line,
            "UPDATE READY // v2.26.0. Download it, then open it to install."
        );
    }

    #[test]
    fn the_same_or_an_older_release_is_up_to_date() {
        let same = offer(
            &release("v2.25.0", Some("neon-strider-2.25.0.apk")),
            "2.25.0",
        )
        .unwrap();
        assert!(!same.newer);
        assert_eq!(same.line, "Up to date: v2.25.0.");
        let older = offer(&release("v2.24.1", None), "2.25.0").unwrap();
        assert!(!older.newer);
    }

    #[test]
    fn a_debug_suffix_compares_as_its_release() {
        assert!(
            !offer(&release("v2.25.0", None), "2.25.0-mock")
                .unwrap()
                .newer
        );
        assert!(
            offer(&release("v2.25.1", None), "2.25.0-mock")
                .unwrap()
                .newer
        );
    }

    #[test]
    fn a_release_still_building_its_apk_says_so() {
        let o = offer(&release("v2.26.0", None), "2.25.0").unwrap();
        assert!(o.newer);
        assert_eq!(o.apk_url, None);
        assert_eq!(
            o.line,
            "v2.26.0 is out, but has no APK yet. Check again soon."
        );
    }

    #[test]
    fn a_reply_that_is_no_release_is_one_sentence() {
        assert_eq!(
            offer("<html>", "2.25.0").unwrap_err(),
            "GitHub's reply could not be read."
        );
    }
}
