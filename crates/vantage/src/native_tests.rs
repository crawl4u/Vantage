//! Runs the whole Vantage guest natively against a recording host.

use crate::guest::Mod;
use crate::host::{self, environment, hud, player_state, settings};
use mod_api::handled_player_mod::Guest;

#[derive(Default)]
pub(crate) struct Recorder {
    /// Profile folders held in memory: folder name, then file name to text.
    /// Profiles whose zips were written, and zips waiting to be imported (a name and its files).
    pub(crate) exported: Vec<String>,
    pub(crate) waiting: Vec<(String, std::collections::BTreeMap<String, String>)>,
    pub(crate) folders: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    /// The player's bindings as the host would list them, and the writes asked of it.
    pub(crate) bindings: Vec<host::input::ActionBinding>,
    pub(crate) written: Vec<(String, String)>,
    surfaces: Vec<String>,
    patches: usize,
    saved: Vec<String>,
    fullbright: Vec<bool>,
    load: Option<String>,
}

impl hud::Api for Recorder {
    fn set_surface(&mut self, json: &str) -> Result<(), String> {
        self.surfaces.push(json.to_owned());
        Ok(())
    }
    fn update_surface(&mut self, _json: &str) -> Result<(), String> {
        self.patches += 1;
        Ok(())
    }
    fn read_viewport(&mut self) -> Option<hud::Viewport> {
        Some(hud::Viewport { width: 427.0, height: 240.0, scale: 3.0 })
    }
    fn measure_text(&mut self, text: &str, _font: hud::Font) -> Result<f32, String> {
        Ok(text.chars().count() as f32 * 6.0)
    }
}

impl environment::Api for Recorder {
    fn set_fullbright(&mut self, enabled: bool) -> Result<(), String> {
        self.fullbright.push(enabled);
        Ok(())
    }
}

impl settings::Api for Recorder {
    fn load(&mut self) -> Result<String, String> {
        self.load.clone().ok_or_else(|| "none".to_owned())
    }

    fn save(&mut self, json: &str) -> Result<(), String> {
        self.saved.push(json.to_owned());
        Ok(())
    }

    fn profile_list(&mut self) -> Result<Vec<String>, String> {
        Ok(self.folders.keys().cloned().collect())
    }

    fn profile_read(&mut self, name: &str, file: &str) -> Result<String, String> {
        self.folders.get(name).and_then(|folder| folder.get(file)).cloned().ok_or_else(|| "no such file".to_owned())
    }

    fn profile_write(&mut self, name: &str, file: &str, text: &str) -> Result<(), String> {
        self.folders.entry(name.to_owned()).or_default().insert(file.to_owned(), text.to_owned());
        Ok(())
    }

    fn profile_remove(&mut self, name: &str) -> Result<(), String> {
        self.folders.remove(name).map(|_| ()).ok_or_else(|| "no such profile".to_owned())
    }

    fn profile_export(&mut self, name: &str) -> Result<String, String> {
        if !self.folders.contains_key(name) {
            return Err("no such profile".to_owned());
        }
        self.exported.push(name.to_owned());
        Ok(format!("memory/{name}.zip"))
    }

    fn profile_import(&mut self) -> Result<Vec<String>, String> {
        let mut made = Vec::new();
        for (name, files) in std::mem::take(&mut self.waiting) {
            let mut name = name;
            while self.folders.contains_key(&name) {
                name.push_str(" 2");
            }
            self.folders.insert(name.clone(), files);
            made.push(name);
        }
        Ok(made)
    }

    fn profile_rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        if self.folders.contains_key(to) {
            return Err("a profile with that name exists".to_owned());
        }
        let folder = self.folders.remove(from).ok_or_else(|| "no such profile".to_owned())?;
        self.folders.insert(to.to_owned(), folder);
        Ok(())
    }
}

impl host::input::Api for Recorder {
    fn read_bindings(&mut self, after: Option<u64>, offset: u32, limit: u32) -> Result<Option<host::input::Bindings>, String> {
        let _ = after;
        let start = (offset as usize).min(self.bindings.len());
        let end = (start + limit as usize).min(self.bindings.len());
        Ok(Some(host::input::Bindings { revision: 1, total: self.bindings.len() as u32, entries: self.bindings[start..end].to_vec() }))
    }

    fn write_binding(&mut self, action: &str, change: &host::input::BindingChange) -> Result<(), String> {
        if let host::input::BindingChange::Assign(key) = change {
            self.written.push((action.to_owned(), key.clone()));
        }
        Ok(())
    }
}

impl player_state::Api for Recorder {
    fn read_fps(&mut self) -> Result<Option<f32>, String> {
        Ok(Some(144.0))
    }
}

macro_rules! refuse {
    ($($module:ident),*) => {$(impl host::$module::Api for Recorder {})*};
}
refuse!(action_filter, camera, clock, events, facts, gameplay, item_use, panel, presentation, render, screen, sound_handling, teleport_handling, terrain, touch, budget, drawing, masks);

#[test]
fn the_whole_guest_runs_natively_and_draws_its_default_hud() {
    let mut recorder = Recorder::default();
    host::scope(&mut recorder, || {
        Mod::init();
        for _ in 0..8 {
            Mod::frame();
        }
    });
    let first = recorder.surfaces.first().expect("the guest published a HUD surface");
    let value: serde_json::Value = serde_json::from_str(first).expect("the surface is JSON");
    assert!(value.get("screen").is_some() && value.get("document").is_some());
}

#[test]
fn fullbright_in_the_settings_reaches_the_host() {
    let mut recorder = Recorder { load: Some("{\"fullbright\":true}".to_owned()), ..Default::default() };
    host::scope(&mut recorder, || {
        Mod::init();
        for _ in 0..8 {
            Mod::frame();
        }
    });
    assert_eq!(recorder.fullbright.first(), Some(&true), "calls: {:?}", recorder.fullbright);
}
