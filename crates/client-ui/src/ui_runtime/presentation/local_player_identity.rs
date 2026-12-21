//! A native-only portrait of the admitted local profile, never a default skin.

use std::sync::Arc;

use ui::mod_panel::local_player_head as identity;

use render_api::StandardSkin;
use render_model::UiTexturePage;

use super::UiPresentationRuntime;

/// The current authority identity and its extracted portrait. Skin allocations are shared.
#[derive(Default)]
pub(super) struct LocalPlayerIdentity {
    source: Option<Source>,
    portrait: Option<UiTexturePage>,
    /// The name and Xbox user ID last told to the mod host, so it is told again only when they change.
    reported: Option<(Arc<str>, Arc<str>)>,
    /// The signed-in player's name for the first-party menu, whatever their skin is.
    menu_name: Option<Arc<str>>,
    /// The default skin's head, worked out once, for a player whose own skin has none to show.
    default_head: Option<UiTexturePage>,
}

/// The head of the default player skin: the vanilla texture once the pack has installed it, else the generated one.
/// The menu shows it for a player whose own skin has no head to read.
fn default_portrait() -> Option<UiTexturePage> {
    let rgba8 = render_model::actor::default_actor_skin_rgba8();
    let side = render_model::actor::actor_skin_side(&rgba8)? as u32;
    render_model::actor::skin_portrait::extract(&StandardSkin {
        width: side,
        height: side,
        rgba8,
        cape: None,
        geometry: None,
    })
}

#[derive(PartialEq, Eq)]
struct Source {
    session: u64,
    actor: u64,
    name: Arc<str>,
    skin: StandardSkin,
}

impl LocalPlayerIdentity {
    /// Re-extracts on profile, skin, actor or session changes, and drops absent identities.
    /// Whether the source changed.
    fn observe(&mut self, source: Option<Source>) -> bool {
        if self.source == source {
            return false;
        }
        self.portrait = source
            .as_ref()
            .and_then(|source| render_model::actor::skin_portrait::extract(&source.skin));
        self.source = source;
        true
    }

    /// Discards a profile captured for an earlier session before any panel paints.
    fn observe_session(&mut self, session: u64) {
        if self
            .source
            .as_ref()
            .is_some_and(|source| source.session != session)
        {
            self.observe(None);
        }
    }

    /// A name accompanies only a usable portrait, with a neutral fallback otherwise.
    fn name(&self) -> &str {
        self.source
            .as_ref()
            .filter(|_| self.portrait.is_some())
            .map_or(identity::DEFAULT_NAME, |source| source.name.as_ref())
    }
}

impl UiPresentationRuntime {
    /// Captures only the current world's admitted local profile. Missing or unsupported
    /// skins clear the old identity; launcher sample/default skins are never substituted.
    /// Whether the identity changed.
    pub(super) fn capture_local_player_identity(
        &mut self,
        local: Option<client_world::ui_read::LocalPlayerUi<'_>>,
        session: u64,
        account_name: &str,
    ) -> bool {
        let mut changed = false;
        // A server may list the player with an empty name (the Hive does): the signed-in account's name stands in.
        let named = |profile: &client_world::PlayerProfile| -> Option<Arc<str>> {
            if !profile.username.trim().is_empty() {
                Some(Arc::clone(&profile.username))
            } else if !account_name.trim().is_empty() {
                Some(Arc::from(account_name))
            } else {
                None
            }
        };
        // Mods granted account access read who is signed in; the host is told when it changes.
        let account = local.as_ref().and_then(|local| local.profile().or_else(|| local.listed_profile())).and_then(|p| named(p).map(|name| (name, Arc::clone(&p.xuid))));
        if account != self.local_player_identity.reported {
            mod_host::set_account(account.as_ref().map(|(name, xuid)| mod_host::AccountData {
                display_name: name.to_string(),
                xuid: xuid.to_string(),
                uuid: String::new(),
                access_token: None,
            }));
            self.local_player_identity.reported = account;
            changed = true;
        }
        let menu_name = local
            .as_ref()
            .and_then(|local| local.profile().or_else(|| local.listed_profile()))
            .and_then(named);
        if menu_name != self.local_player_identity.menu_name {
            self.local_player_identity.menu_name = menu_name;
            changed = true;
        }
        let source = local.and_then(|local| {
            let actor = local.runtime_id();
            let profile = local.profile().or_else(|| local.listed_profile())?;
            let protocol::PlayerSkin::Standard(skin) = &profile.skin else {
                return None;
            };
            let name = named(profile)?;
            Some(Source {
                session,
                actor,
                name,
                skin: skin.clone(),
            })
        });
        self.local_player_identity.observe(source) | changed
    }

    /// Prepares the heads of the server's player list for the mod that asked for them, and drops them when none does.
    /// The portraits are rebuilt only when the roster or the hat setting changed.
    pub(super) fn sync_roster_heads(&mut self, runtime: &crate::ui_runtime::UiRuntime) {
        use ui_screens::player_list::{MOD_PORTRAIT_RASTER_NAMESPACE, mod_head, mod_head_key};
        let Some(engine) = self.engine.as_deref() else {
            return;
        };
        let Some(with_hat) = self.screens.mod_ui.roster_heads_wanted() else {
            if self.roster_heads.take().is_some() {
                engine.textures.lock().set_client_rasters(MOD_PORTRAIT_RASTER_NAMESPACE, &Default::default());
                self.screens.mod_ui.set_roster_heads(Vec::new());
            }
            return;
        };
        let revision = runtime.session.player_roster.revision();
        if self.roster_heads == Some((revision, with_hat)) {
            return;
        }
        let mut images = std::collections::BTreeMap::new();
        let keys = runtime
            .session
            .player_roster
            .rows()
            .iter()
            .map(|row| {
                let image = mod_head(row.skin.as_ref(), with_hat);
                let key = mod_head_key(&image);
                images.entry(key.clone()).or_insert(image);
                key
            })
            .collect();
        engine.textures.lock().set_client_rasters(MOD_PORTRAIT_RASTER_NAMESPACE, &images);
        self.screens.mod_ui.set_roster_heads(keys);
        self.roster_heads = Some((revision, with_hat));
    }

    /// Installs the current portrait in whichever atlas owns this frame's engine, then
    /// publishes read-only bindings after all extension-owned values have been prepared.
    pub(super) fn publish_local_player_identity(&mut self, session: u64) {
        self.local_player_identity.observe_session(session);
        if let Some(engine) = self.engine.as_deref() {
            engine
                .textures
                .lock()
                .set_local_player_head(self.local_player_identity.portrait.as_ref());
            // The first-party menu shows a head always: the player's own, else the default skin's.
            let identity = &mut self.local_player_identity;
            if identity.portrait.is_none() && identity.default_head.is_none() {
                identity.default_head = default_portrait();
            }
            let menu_head = identity.portrait.as_ref().or(identity.default_head.as_ref());
            engine.textures.lock().set_menu_player_head(menu_head);
        }
        self.screens
            .mod_ui
            .set_menu_player_name(self.local_player_identity.menu_name.as_ref());
        self.screens.mod_ui.set_local_player_panel_identity(
            self.local_player_identity.name(),
            self.local_player_identity.portrait.is_some(),
        );
    }
}

#[cfg(test)]
mod tests;
