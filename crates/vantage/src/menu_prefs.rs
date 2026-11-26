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
    /// The icon chosen for each profile, by slot (an index into the Profiles page's icons).
    pub profile_icons: Vec<u8>,
    /// Which profiles are favourites, by slot.
    pub profile_stars: Vec<bool>,
    /// The profile last made or applied, by name, shown with a bright outline.
    pub active_profile: Option<String>,
    /// A profile keeps the game's own key bindings too: saving one stores them and applying one restores them.
    pub separate_controls: bool,
    /// The menu opens on the page it was left on, also after the game restarts.
    pub remember_page: bool,
    /// The page last open: a tab number, or a number from the toolkit's own pages (`menu_v2::VIRTUAL_BASE` up).
    pub last_page: usize,
}

impl Default for MenuPrefs {
    fn default() -> Self {
        Self { more_actions: true, animations: true, reduce_transparency: false, flipped: Vec::new(), profile_icons: Vec::new(), profile_stars: Vec::new(), active_profile: None, separate_controls: true, remember_page: true, last_page: 0 }
    }
}

/// Most flipped sections kept.
pub const MAX_FLIPPED: usize = 200;

/// How many icons a profile can wear: the Profiles page cycles through them.
pub const PROFILE_ICONS: usize = 10;

/// Each preference as (control id, name, help).
pub const PREFS: [(&str, &str, &str); 4] = [
    ("pref_more_actions", "Show more actions button", "Shows the dots on a row under the pointer. A right click still opens the same menu."),
    ("pref_animations", "Animations", "Opens, closes and changes pages with a motion. Off shows each at once."),
    ("pref_reduce_transparency", "Reduce transparency", "Makes the panels solid instead of see-through."),
    ("pref_remember_page", "Remember last page", "Opens the menu on the page you left it on, also after restarting the game."),
];

impl MenuPrefs {
    /// The icon of a profile.
    #[must_use]
    pub fn icon(&self, slot: usize) -> u8 {
        self.profile_icons.get(slot).copied().unwrap_or(0)
    }

    /// Whether a profile is a favourite.
    #[must_use]
    pub fn starred(&self, slot: usize) -> bool {
        self.profile_stars.get(slot).copied().unwrap_or(false)
    }

    /// Sets a profile's icon, growing the list as needed.
    pub fn set_icon(&mut self, slot: usize, icon: u8) {
        if self.profile_icons.len() <= slot {
            self.profile_icons.resize(slot + 1, 0);
        }
        self.profile_icons[slot] = icon;
    }

    /// Sets whether a profile is a favourite.
    pub fn set_star(&mut self, slot: usize, on: bool) {
        if self.profile_stars.len() <= slot {
            self.profile_stars.resize(slot + 1, false);
        }
        self.profile_stars[slot] = on;
    }

    /// Forgets a profile's icon and star, when the profile is deleted.
    pub fn forget(&mut self, slot: usize) {
        if let Some(icon) = self.profile_icons.get_mut(slot) {
            *icon = 0;
        }
        if let Some(star) = self.profile_stars.get_mut(slot) {
            *star = false;
        }
    }

    /// The switch behind control `id`.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<bool> {
        Some(match id {
            "pref_more_actions" => self.more_actions,
            "pref_animations" => self.animations,
            "pref_reduce_transparency" => self.reduce_transparency,
            "pref_remember_page" => self.remember_page,
            _ => return None,
        })
    }

    /// Sets the switch behind control `id`; false when there is none.
    pub fn set(&mut self, id: &str, on: bool) -> bool {
        match id {
            "pref_more_actions" => self.more_actions = on,
            "pref_animations" => self.animations = on,
            "pref_reduce_transparency" => self.reduce_transparency = on,
            "pref_remember_page" => self.remember_page = on,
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
