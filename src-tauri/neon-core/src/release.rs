//! Release versions, shared by the desktop's updater (`update.rs`) and the
//! phone's update check (`pocket_update.rs`, #562).

/// A version as (major, minor, patch, is_release). A pre-release ("1.3.0-beta")
/// sorts before its release.
pub type Version = (u64, u64, u64, bool);

/// "v1.2.3", "1.2.3" or "1.2.3-beta.1"; None if it isn't one.
pub fn parse_version(s: &str) -> Option<Version> {
    let s = s.trim().trim_start_matches('v');
    let s = s.split('+').next()?;
    let (core, pre) = match s.split_once('-') {
        Some((core, pre)) => (core, !pre.is_empty()),
        None => (s, false),
    };
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let v = (parts.next()??, parts.next()??, parts.next()??, !pre);
    parts.next().is_none().then_some(v)
}

/// `a` is a later version than `b`. Unparseable versions are never newer.
pub fn is_newer(a: &str, b: &str) -> bool {
    match (parse_version(a), parse_version(b)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_releases() {
        assert_eq!(parse_version("v2.25.0"), Some((2, 25, 0, true)));
        assert!(is_newer("v2.26.0", "2.25.9"));
        assert!(!is_newer("v2.25.0", "2.25.0"));
    }
}
