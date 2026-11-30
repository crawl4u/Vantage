//! Read-only local identity bindings owned by the native host.

use std::sync::Arc;

use ui::mod_panel::local_player_head as identity;

use json_ui::{DataSource, Scalar};
use ui_engine::atlas::{LOCAL_PLAYER_HEAD, MENU_PLAYER_HEAD};

use crate::ModUi;

/// Values applied after extension bindings whenever a personal panel paints.
pub(super) struct LocalPlayerIdentity {
    name: String,
    available: bool,
    /// The portrait texture of each row of the server's player list, by row; empty where a row has none.
    roster_heads: Vec<String>,
}

impl Default for LocalPlayerIdentity {
    fn default() -> Self {
        Self {
            name: identity::DEFAULT_NAME.into(),
            available: false,
            roster_heads: Vec::new(),
        }
    }
}

impl LocalPlayerIdentity {
    /// Writes reserved host values only when changed, preserving retained layout caches.
    pub(super) fn write(&self, data: &mut Arc<DataSource>) {
        let head = if self.available {
            LOCAL_PLAYER_HEAD
        } else {
            ""
        };
        self.write_roster_heads(data);
        if matches!(data.global_value(identity::NAME), Some(Scalar::Text(name)) if name == &self.name)
            && data.global_value(identity::AVAILABLE) == Some(&Scalar::Bool(self.available))
            && data.global_value(identity::UNAVAILABLE) == Some(&Scalar::Bool(!self.available))
            && matches!(data.global_value(identity::HEAD), Some(Scalar::Text(value)) if value == head)
            && matches!(data.global_value(identity::MENU_HEAD), Some(Scalar::Text(value)) if value == MENU_PLAYER_HEAD)
        {
            return;
        }
        let values = [
            (identity::NAME, Scalar::Text(self.name.clone())),
            (identity::AVAILABLE, Scalar::Bool(self.available)),
            (identity::UNAVAILABLE, Scalar::Bool(!self.available)),
            (identity::HEAD, Scalar::Text(head.into())),
            (identity::MENU_HEAD, Scalar::Text(MENU_PLAYER_HEAD.into())),
        ];
        let data = Arc::make_mut(data);
        for (key, value) in values {
            data.set_global(key, value);
        }
    }
}

impl LocalPlayerIdentity {
    /// Writes each player list row's portrait texture to its `#roster_head_<row>` binding, only where it changed.
    fn write_roster_heads(&self, data: &mut Arc<DataSource>) {
        let stale = self.roster_heads.iter().enumerate().any(|(row, key)| {
            !matches!(data.global_value(&identity::roster_head(row)), Some(Scalar::Text(value)) if value == key)
        });
        if !stale {
            return;
        }
        let data = Arc::make_mut(data);
        for (row, key) in self.roster_heads.iter().enumerate() {
            data.set_global(identity::roster_head(row), Scalar::Text(key.clone()));
        }
    }
}

impl ModUi {
    /// Tells the first-party menu whose head and name its sidebar shows. The head itself is the host's menu raster.
    pub fn set_menu_player_name(&self, name: Option<&Arc<str>>) {
        vantage_gui::bridge::set_player(name);
    }

    /// Sets the portrait texture of each row of the server's player list, which surfaces bind through
    /// `#roster_head_<row>`; whether they changed. A row without a portrait has an empty texture.
    pub fn set_roster_heads(&mut self, heads: Vec<String>) -> bool {
        if self.local_player_identity.roster_heads == heads {
            return false;
        }
        self.local_player_identity.roster_heads = heads;
        true
    }

    /// Asks for the player list's portraits to be prepared: `Some(true)` with their hat layer, `Some(false)` without it,
    /// `None` when no surface draws them. Whether the request changed.
    pub fn set_roster_heads_wanted(&mut self, wanted: Option<bool>) -> bool {
        std::mem::replace(&mut self.roster_heads_wanted, wanted) != wanted
    }

    /// What the mod asked for: see [`Self::set_roster_heads_wanted`].
    #[must_use]
    pub fn roster_heads_wanted(&self) -> Option<bool> {
        self.roster_heads_wanted
    }

    /// Publishes host identity without transferring skin texels to an extension.
    /// An absent portrait uses the neutral panel artwork and the name `Player`.
    pub fn set_local_player_panel_identity(&mut self, name: &str, available: bool) {
        let name = if available && !name.trim().is_empty() {
            name
        } else {
            identity::DEFAULT_NAME
        };
        if self.local_player_identity.name != name {
            self.local_player_identity.name = name.into();
        }
        self.local_player_identity.available = available;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_players_heads_are_written_by_row_and_only_when_they_change() {
        let mut host = ModUi::default();
        assert!(host.set_roster_heads(vec!["client-raster:roster-head/a".into(), String::new()]));
        assert!(!host.set_roster_heads(vec!["client-raster:roster-head/a".into(), String::new()]), "the same heads change nothing");
        let mut data = Arc::new(DataSource::new());
        host.local_player_identity.write(&mut data);
        assert_eq!(data.global_value(&identity::roster_head(0)), Some(&Scalar::Text("client-raster:roster-head/a".into())));
        assert_eq!(data.global_value(&identity::roster_head(1)), Some(&Scalar::Text(String::new())));
        let before = Arc::as_ptr(&data);
        host.local_player_identity.write(&mut data);
        assert_eq!(Arc::as_ptr(&data), before, "unchanged heads leave the data alone");
        assert!(host.set_roster_heads(vec!["client-raster:roster-head/b".into()]));
        host.local_player_identity.write(&mut data);
        assert_eq!(data.global_value(&identity::roster_head(0)), Some(&Scalar::Text("client-raster:roster-head/b".into())));
    }

    #[test]
    fn the_heads_request_reports_changes() {
        let mut host = ModUi::default();
        assert_eq!(host.roster_heads_wanted(), None);
        assert!(host.set_roster_heads_wanted(Some(true)));
        assert!(!host.set_roster_heads_wanted(Some(true)));
        assert!(host.set_roster_heads_wanted(Some(false)) && host.set_roster_heads_wanted(None));
    }

    #[test]
    fn local_player_identity_overrides_guest_values_and_preserves_unchanged_data() {
        let mut host = ModUi::default();
        let mut guest = DataSource::new();
        guest.set_global(identity::NAME, Scalar::Text("Forged".into()));
        guest.set_global(identity::AVAILABLE, Scalar::Bool(true));
        let mut data = Arc::new(guest);
        host.local_player_identity.write(&mut data);
        assert_eq!(
            data.global_value(identity::NAME),
            Some(&Scalar::Text(identity::DEFAULT_NAME.into()))
        );
        assert_eq!(
            data.global_value(identity::HEAD),
            Some(&Scalar::Text(String::new()))
        );
        assert_eq!(
            data.global_value(identity::AVAILABLE),
            Some(&Scalar::Bool(false))
        );
        assert_eq!(
            data.global_value(identity::UNAVAILABLE),
            Some(&Scalar::Bool(true))
        );
        host.set_local_player_panel_identity("Current", true);
        host.local_player_identity.write(&mut data);
        assert_eq!(
            data.global_value(identity::NAME),
            Some(&Scalar::Text("Current".into()))
        );
        assert_eq!(
            data.global_value(identity::HEAD),
            Some(&Scalar::Text(LOCAL_PLAYER_HEAD.into()))
        );
        let retained = Arc::clone(&data);
        let (_, allocation) = test_alloc::measure(|| {
            host.set_local_player_panel_identity("Current", true);
            host.local_player_identity.write(&mut data);
        });
        assert_eq!(allocation.calls, 0);
        assert!(Arc::ptr_eq(&retained, &data));
        host.set_local_player_panel_identity("Current", false);
        host.local_player_identity.write(&mut data);
        assert_eq!(
            data.global_value(identity::NAME),
            Some(&Scalar::Text(identity::DEFAULT_NAME.into()))
        );
        assert_eq!(
            data.global_value(identity::AVAILABLE),
            Some(&Scalar::Bool(false))
        );
    }
}
