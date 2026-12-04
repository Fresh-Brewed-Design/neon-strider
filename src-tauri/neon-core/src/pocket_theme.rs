//! The phone's THEME setting (#563): NEON, the deck's own dark palette, or
//! MATERIAL_YOU, the phone's wallpaper colours on Android 12 and later in
//! the system's light or dark. Kept in the phone's database beside the Labs
//! switches, so the app reads it from neon-core, never from Kotlin prefs.

use crate::pocket_haven::Store;
use rusqlite::{params, OptionalExtension};

/// Settings key: the phone's theme, "neon" or "material_you". The desktop
/// has no such key; it is always NEON.
pub const KEY_THEME: &str = "phone_theme";

/// How the phone app looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum PhoneTheme {
    /// The deck's dark neon palette, whatever the system's light or dark.
    #[default]
    Neon,
    /// Android's dynamic colours, following the system's light or dark.
    MaterialYou,
}

impl PhoneTheme {
    pub fn as_str(self) -> &'static str {
        match self {
            PhoneTheme::Neon => "neon",
            PhoneTheme::MaterialYou => "material_you",
        }
    }

    /// A stored value; anything unknown is NEON, the default.
    pub fn parse(raw: &str) -> Self {
        match raw {
            "material_you" => PhoneTheme::MaterialYou,
            _ => PhoneTheme::Neon,
        }
    }
}

/// The stored theme, NEON when none is stored or the database can't be read.
pub fn load(store: &impl Store) -> PhoneTheme {
    store
        .db(|c| {
            c.query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![KEY_THEME],
                |r| r.get::<_, String>(0),
            )
            .optional()
        })
        .ok()
        .flatten()
        .map(|raw| PhoneTheme::parse(&raw))
        .unwrap_or_default()
}

/// Keep `theme` in the phone's database.
pub fn save(store: &impl Store, theme: PhoneTheme) -> Result<(), String> {
    store.db(|c| {
        c.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![KEY_THEME, theme.as_str()],
        )
        .map(|_| ())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence;
    use rusqlite::Connection;
    use std::sync::Mutex;

    struct Mem(Mutex<Connection>);

    impl Store for Mem {
        fn db<T>(
            &self,
            f: impl FnOnce(&mut Connection) -> rusqlite::Result<T>,
        ) -> Result<T, String> {
            f(&mut self.0.lock().unwrap()).map_err(|e| e.to_string())
        }
    }

    fn mem() -> Mem {
        Mem(Mutex::new(persistence::memory_db()))
    }

    #[test]
    fn neon_is_the_default() {
        assert_eq!(load(&mem()), PhoneTheme::Neon);
    }

    #[test]
    fn the_theme_is_kept() {
        let store = mem();
        save(&store, PhoneTheme::MaterialYou).unwrap();
        assert_eq!(load(&store), PhoneTheme::MaterialYou);
        save(&store, PhoneTheme::Neon).unwrap();
        assert_eq!(load(&store), PhoneTheme::Neon);
    }

    #[test]
    fn an_unknown_value_reads_as_neon() {
        assert_eq!(PhoneTheme::parse("sepia"), PhoneTheme::Neon);
        for t in [PhoneTheme::Neon, PhoneTheme::MaterialYou] {
            assert_eq!(PhoneTheme::parse(t.as_str()), t);
        }
    }
}
