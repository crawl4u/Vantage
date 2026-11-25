//! Profiles kept as folders: each profile is a folder holding its whole settings and a small file for its icon and
//! star. The folders are made, read and removed through the host; the settings file keeps only which profile is active.
//!
//! A profile holds everything the settings do, such as waypoints and starred mods, which the share codes leave out. A
//! code is how one is sent to someone else.

use serde::{Deserialize, Serialize};

use crate::config::Settings;
use crate::host::settings as files;

/// The file in a profile's folder with its settings.
pub const SETTINGS_FILE: &str = "settings.json";
/// The file in a profile's folder with its icon and star.
pub const META_FILE: &str = "meta.json";
/// The most profiles that can be kept.
pub const MAX_PROFILES: usize = 512;
/// The most characters of a profile's name.
pub const NAME_CHARS: usize = 32;

/// What a profile's folder says about it besides its settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Meta {
    pub icon: u8,
    pub starred: bool,
}

/// A profile as the page lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub icon: u8,
    pub starred: bool,
}

const RESERVED: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Whether `name` is safe to use as a folder's name on any system the client runs on: no path parts, no characters
/// Windows refuses, no device names, no dots or spaces at the end.
#[must_use]
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= NAME_CHARS
        && name == name.trim()
        && !name.ends_with('.')
        && !name.chars().any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        && !RESERVED.contains(&name.split('.').next().unwrap_or("").to_ascii_lowercase().as_str())
}

/// A name as typed, made valid: control and forbidden characters dropped, trimmed, cut to `NAME_CHARS`. Empty when
/// nothing usable is left.
#[must_use]
pub fn clean_name(text: &str) -> String {
    let kept: String = text.chars().filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')).collect();
    let cut: String = kept.trim().chars().take(NAME_CHARS).collect();
    let name = cut.trim().trim_end_matches('.').trim_end().to_owned();
    if valid_name(&name) { name } else { String::new() }
}

/// `wanted` cleaned and, when a profile has that name already (in any case), numbered: "Ranked", "Ranked 2". With no
/// usable name it is "Profile".
#[must_use]
pub fn unique_name(existing: &[Entry], wanted: &str) -> String {
    let taken = |name: &str| existing.iter().any(|entry| entry.name.eq_ignore_ascii_case(name));
    let cleaned = clean_name(wanted);
    let base = if cleaned.is_empty() { "Profile".to_owned() } else { cleaned };
    if !taken(&base) {
        return base;
    }
    let stem = base.chars().take(NAME_CHARS - 4).collect::<String>().trim_end().to_owned();
    (2..).map(|n| format!("{stem} {n}")).find(|name| !taken(name)).unwrap_or(stem)
}

/// The profiles that exist, by name.
#[must_use]
pub fn list() -> Vec<Entry> {
    let Ok(mut names) = files::profile_list() else { return Vec::new() };
    names.retain(|name| valid_name(name));
    names.sort_by_key(|name| name.to_lowercase());
    names.truncate(MAX_PROFILES);
    names
        .into_iter()
        .map(|name| {
            let meta = files::profile_read(&name, META_FILE).ok().and_then(|text| serde_json::from_str::<Meta>(&text).ok()).unwrap_or_default();
            Entry { name, icon: meta.icon, starred: meta.starred }
        })
        .collect()
}

/// Writes a profile's folder: its settings in full and its look.
pub fn write(name: &str, settings: &Settings, meta: &Meta) -> Result<(), String> {
    if !valid_name(name) {
        return Err("that name cannot be used".into());
    }
    files::profile_write(name, SETTINGS_FILE, &settings.to_json())?;
    set_meta(name, meta)
}

/// Writes a profile's icon and star.
pub fn set_meta(name: &str, meta: &Meta) -> Result<(), String> {
    files::profile_write(name, META_FILE, &serde_json::to_string(meta).map_err(|e| e.to_string())?)
}

/// A profile's settings.
pub fn read(name: &str) -> Result<Settings, String> {
    let text = files::profile_read(name, SETTINGS_FILE)?;
    if text.trim().is_empty() {
        return Err("that profile is empty".into());
    }
    Ok(Settings::from_json(&text))
}

/// A profile's icon and star.
#[must_use]
pub fn meta(name: &str) -> Meta {
    files::profile_read(name, META_FILE).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// The settings a profile gives when it is applied: its own, except what belongs to the person rather than the setup (the
/// menu key, the look and behaviour of the menu, and which profile is active).
#[must_use]
pub fn applied(profile: Settings, current: &Settings, name: &str) -> Settings {
    let mut next = profile;
    next.menu_key = current.menu_key.clone();
    next.menu_light = current.menu_light;
    next.menu_prefs = current.menu_prefs.clone();
    next.menu_prefs.active_profile = Some(name.to_owned());
    next.sanitize();
    next
}

/// Copies a profile under a new name.
pub fn copy(from: &str, to: &str) -> Result<(), String> {
    if !valid_name(to) {
        return Err("that name cannot be used".into());
    }
    for file in [SETTINGS_FILE, META_FILE] {
        if let Ok(text) = files::profile_read(from, file) {
            files::profile_write(to, file, &text)?;
        }
    }
    Ok(())
}

/// Renames a profile's folder.
pub fn rename(from: &str, to: &str) -> Result<(), String> {
    if !valid_name(to) {
        return Err("that name cannot be used".into());
    }
    files::profile_rename(from, to)
}

/// Removes a profile's folder.
pub fn remove(name: &str) -> Result<(), String> {
    files::profile_remove(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_tests::Recorder;

    fn entry(name: &str) -> Entry {
        Entry { name: name.to_owned(), ..Entry::default() }
    }

    #[test]
    fn names_are_safe_folder_names() {
        for good in ["Ranked", "PvP 2", "a.b", "Ünï", "x"] {
            assert!(valid_name(good), "{good}");
        }
        for bad in ["", " lead", "trail ", "dots.", "a/b", "a\\b", "..", "con", "NUL.txt", "a:b", "q?", &"x".repeat(NAME_CHARS + 1)] {
            assert!(!valid_name(bad), "{bad:?}");
        }
        assert_eq!(clean_name("  Pvp: <look>\u{7}?  "), "Pvp look");
        assert_eq!(clean_name("con"), "");
        assert_eq!(clean_name("///"), "");
        assert_eq!(clean_name(&"y".repeat(100)).chars().count(), NAME_CHARS);
    }

    #[test]
    fn a_taken_name_is_numbered_in_any_case_and_an_empty_one_is_profile() {
        let have = [entry("Ranked"), entry("ranked 2")];
        assert_eq!(unique_name(&have, "Scrims"), "Scrims");
        assert_eq!(unique_name(&have, "RANKED"), "RANKED 3");
        assert_eq!(unique_name(&have, ""), "Profile");
        assert_eq!(unique_name(&[entry("Profile")], "///"), "Profile 2");
    }

    #[test]
    fn a_profile_is_a_folder_with_its_settings_and_look_and_is_listed_copied_renamed_and_removed() {
        let mut host = Recorder::default();
        crate::host::scope(&mut host, || {
            let mut settings = Settings::default();
            settings.borders = true;
            settings.gameplay.waypoints.push(crate::waypoints::Waypoint { name: "Home".into(), world: "w".into(), dimension: 0, pos: [1, 2, 3], color: 0, visible: true, group: String::new() });
            write("Ranked", &settings, &Meta { icon: 3, starred: true }).unwrap();
            assert_eq!(list(), [Entry { name: "Ranked".into(), icon: 3, starred: true }]);
            // The folder holds everything, including what a share code leaves out.
            let back = read("Ranked").unwrap();
            assert!(back.borders && back.gameplay.waypoints.len() == 1);
            copy("Ranked", "Ranked copy").unwrap();
            rename("Ranked copy", "Scrims").unwrap();
            assert_eq!(list().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Ranked", "Scrims"]);
            assert_eq!(meta("Scrims"), Meta { icon: 3, starred: true });
            remove("Ranked").unwrap();
            assert_eq!(list().len(), 1);
            assert!(read("Ranked").is_err());
            assert!(write("a/b", &settings, &Meta::default()).is_err() && rename("Scrims", "..").is_err() && copy("Scrims", "con").is_err());
        });
    }

    #[test]
    fn applying_a_profile_keeps_what_belongs_to_the_person() {
        let mut profile = Settings::default();
        profile.borders = true;
        profile.menu_key = "KeyP".into();
        profile.menu_light = true;
        let mut current = Settings::default();
        current.menu_key = "KeyG".into();
        current.menu_prefs.animations = false;
        let next = applied(profile, &current, "Ranked");
        assert!(next.borders, "the profile's setup");
        assert_eq!((next.menu_key.as_str(), next.menu_light, next.menu_prefs.animations), ("KeyG", false, false), "the person's own");
        assert_eq!(next.menu_prefs.active_profile.as_deref(), Some("Ranked"));
    }
}
