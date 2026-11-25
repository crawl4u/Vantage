//! The menu's own preferences: how its rows, motion and glass behave. They belong to the person, not to a layout.

use serde::{Deserialize, Serialize};

/// The preferences of the menu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MenuPrefs {
    /// A row shows its "more actions" dots while the pointer is on it.
    pub more_actions: bool,
    /// The menu opens, closes and changes page with a motion.
    pub animations: bool,
    /// The panels are opaque instead of see-through.
    pub reduce_transparency: bool,
    /// The page sections the player flipped from how they start, as `tab:heading`.
    pub flipped: Vec<String>,
}

impl Default for MenuPrefs {
    fn default() -> Self {
        Self { more_actions: true, animations: true, reduce_transparency: false, flipped: Vec::new() }
    }
}

/// Most flipped sections kept.
pub const MAX_FLIPPED: usize = 200;

/// Each preference as (control id, name, help).
pub const PREFS: [(&str, &str, &str); 3] = [
    ("pref_more_actions", "Show more actions button", "Shows the dots on a row under the pointer. A right click still opens the same menu."),
    ("pref_animations", "Animations", "Opens, closes and changes pages with a motion. Off shows each at once."),
    ("pref_reduce_transparency", "Reduce transparency", "Makes the panels solid instead of see-through."),
];

impl MenuPrefs {
    /// The switch behind control `id`.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<bool> {
        Some(match id {
            "pref_more_actions" => self.more_actions,
            "pref_animations" => self.animations,
            "pref_reduce_transparency" => self.reduce_transparency,
            _ => return None,
        })
    }

    /// Sets the switch behind control `id`; false when there is none.
    pub fn set(&mut self, id: &str, on: bool) -> bool {
        match id {
            "pref_more_actions" => self.more_actions = on,
            "pref_animations" => self.animations = on,
            "pref_reduce_transparency" => self.reduce_transparency = on,
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preference_reads_and_writes_by_its_id() {
        let mut prefs = MenuPrefs::default();
        for (id, _, _) in PREFS {
            let was = prefs.get(id).expect("a switch");
            assert!(prefs.set(id, !was));
            assert_eq!(prefs.get(id), Some(!was));
        }
        assert!(!prefs.set("nope", true) && prefs.get("nope").is_none());
    }
}
