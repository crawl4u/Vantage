//! Card artwork the host layout editor previews, and the vanilla HUD elements mods hide.

pub(super) mod template;

use crate::ModUi;
use ui::mod_hud::HiddenElements;

impl ModUi {
    /// Vanilla HUD elements loaded mods hide, combined.
    pub fn set_hidden_hud_elements(&mut self, hidden: HiddenElements) {
        self.hidden_elements = hidden;
    }

    /// Keeps the game's own player list off the screen while the Vantage mod draws its own; whether that changed.
    pub fn set_native_player_list_hidden(&mut self, hidden: bool) -> bool {
        std::mem::replace(&mut self.native_player_list_hidden, hidden) != hidden
    }

    /// Whether the game's own player list is kept off the screen.
    pub fn native_player_list_hidden(&self) -> bool {
        self.native_player_list_hidden
    }

    /// Vanilla HUD elements not drawn while the gameplay HUD shows.
    pub fn hidden_hud_elements(&self) -> HiddenElements {
        self.hidden_elements
    }
}
