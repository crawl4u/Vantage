//! The redesigned menu, built from the mod's own tables and settings (see `vantage-ui`).
//!
//! The pages are pure functions of the settings: they return the panel description the host draws.
//! Their controls are declared with the ids the old menu's handlers already know
//! (`PanelState::event`, `PanelState::field`), so presses and typed text reach the same settings.

use std::sync::OnceLock;

use vantage_ui::{
    icons,
    mods::{self, Card, Filter, Ids, Sort, State},
    options::{self, Group, Opt},
    shell::{Backdrop, Entry, Section, Shell},
    tokens::Palette,
};

use crate::config::Settings;
use crate::menu::Value;
use crate::menu_controls::{COLLECTION, CONTROLS, DOC_CONTROLS, Kind, MODS, MODS_PAGE, TABS};
use crate::panel::PanelState;

/// The Mods page's category names, by the category number in `MODS`.
pub const CATEGORIES: [&str; 3] = ["HUD", "Visual", "Mechanic"];

/// The generated collection's items, parsed once.
fn collection_items() -> &'static [serde_json::Value] {
    static ITEMS: OnceLock<Vec<serde_json::Value>> = OnceLock::new();
    ITEMS.get_or_init(|| {
        let collection: serde_json::Value = serde_json::from_str(COLLECTION).unwrap_or_default();
        collection["items"].as_array().cloned().unwrap_or_default()
    })
}

/// The cards' display names, in `MODS` order.
fn names() -> Vec<&'static str> {
    collection_items()
        .iter()
        .map(|item| item["values"]["#item_name"].as_str().unwrap_or(""))
        .collect()
}

/// Each card's icon, in `MODS` order, from the generated collection.
fn card_icons() -> Vec<&'static str> {
    collection_items()
        .iter()
        .map(|item| item["values"]["#item_icon"].as_str().unwrap_or(""))
        .collect()
}

/// The id of each card's open button, in `MODS` order: the control that opens the mod's settings, or an id
/// nothing handles for a mod with no settings page. A page of its own (`tab_<n>`) always opens; an element's
/// options (`opt_<n>`) only when the old card showed a settings button.
fn open_ids() -> &'static [String] {
    static IDS: OnceLock<Vec<String>> = OnceLock::new();
    IDS.get_or_init(|| {
        collection_items()
            .iter()
            .enumerate()
            .map(|(i, item)| {
                // The collection numbers controls within the Mods page's own document.
                let local = item["controls"]["options"].as_u64().unwrap_or(0) as usize;
                let id = DOC_CONTROLS[MODS_PAGE]
                    .get(local)
                    .and_then(|global| CONTROLS.get(usize::from(*global)))
                    .map_or("", |control| control.1);
                let gear = item["values"]["#item_gear"].as_bool() == Some(true);
                if id.starts_with("tab_") || (gear && !id.is_empty()) {
                    id.to_owned()
                } else {
                    format!("none_{}", MODS.get(i).map_or("", |m| m.0))
                }
            })
            .collect()
    })
}

/// One card per mod, with its switch and favourite taken from `settings`.
#[must_use]
/// The screen effects, each a card of the Mods page beside the mods: its switch's id and its name. A card opens the Effects page.
pub const EFFECT_CARDS: [(&str, &str); 8] = [("fx_tint_on", "Damage tint"), ("fx_blur_on", "Motion blur"), ("fx_vig_on", "Vignette"), ("fx_grade_on", "Colour grading"), ("fx_sky_on", "Custom sky"), ("fx_snd_on", "Better Sounds"), ("fx_nick_on", "Nick hider"), ("fx_tab_on", "Tab list")];
/// The open id of each effect's card, in the order of `EFFECT_CARDS`: the toolkit answers it by showing that effect's page.
pub const EFFECT_OPEN: [&str; 8] = ["open_fx_0", "open_fx_1", "open_fx_2", "open_fx_3", "open_fx_4", "open_fx_5", "open_fx_6", "open_fx_7"];
/// The first of the effects' own pages, one for each of `EFFECT_CARDS`.
pub const EFFECT_PAGE: usize = 109;
/// The page of options that match what was typed in the Mods page's search.
pub const SEARCH: usize = 140;
/// The effects' pages sit below the search page: a page number is one page.
const _: () = assert!(EFFECT_PAGE + EFFECT_CARDS.len() <= SEARCH && PROFILES < EFFECT_PAGE);
/// The Mods page's extra chip that opens the option search, and its number.
pub const SEARCH_CHIP: usize = 900;
/// The pages whose options the search looks through: each mod's own page.
const SEARCHED_PAGES: [usize; 19] = [3, 4, 5, 9, 10, 11, 12, 13, 14, 15, 16, 19, 20, 21, 22, 23, 24, 25, 17];

/// One option that matches a search: its page, the page's name, its name and its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionHit {
    pub tab: usize,
    pub page: String,
    pub label: String,
    pub id: String,
}

/// The options of every mod's page whose name (or line of help) holds every word of `query`.
#[must_use]
pub fn search_options(settings: &Settings, state: &PanelState, query: &str) -> Vec<OptionHit> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_owned).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for tab in SEARCHED_PAGES {
        if tab == WAYPOINTS_PAGE {
            continue;
        }
        with_page(settings, state, tab, &mut |view| {
            for group in view.groups {
                for opt in group.options {
                    if matches!(opt.kind, options::Kind::Info) {
                        continue;
                    }
                    let hay = format!("{} {} {}", opt.label, opt.help.unwrap_or(""), view.title).to_lowercase();
                    if words.iter().all(|word| hay.contains(word.as_str())) {
                        hits.push(OptionHit { tab, page: view.title.to_owned(), label: opt.label.to_owned(), id: opt.id.strip_prefix("choose_").unwrap_or(opt.id).to_owned() });
                    }
                }
            }
        });
    }
    hits.truncate(60);
    hits
}

/// The page of options that match the search, a section for each page with a button that opens it on the option.
fn search_view<R>(settings: &Settings, state: &PanelState, f: &mut dyn FnMut(&PageView<'_>) -> R) -> R {
    let hits = search_options(settings, state, state.search_text());
    let ids: Vec<String> = hits.iter().map(|hit| format!("jump_{}:{}", hit.tab, hit.id)).collect();
    let opts: Vec<Opt<'_>> = hits.iter().zip(&ids).map(|(hit, id)| Opt { id, label: &hit.label, help: None, kind: options::Kind::Button { label: "Show" }, changed: false }).collect();
    let mut groups: Vec<Group<'_>> = Vec::new();
    let mut start = 0;
    for end in 1..=opts.len() {
        if end == opts.len() || hits[end].page != hits[start].page {
            groups.push(Group { title: &hits[start].page, collapsed: false, options: &opts[start..end] });
            start = end;
        }
    }
    let title = format!("Options matching \"{}\"", state.search_text());
    if groups.is_empty() {
        let none = [Opt { id: "note", label: "No option matches. Try another word.", help: None, kind: options::Kind::Info, changed: false }];
        let group = [Group { title: "No matches", collapsed: false, options: &none }];
        return f(&PageView { title: &title, groups: &group, popup: None, picker: None, element: "", has_text: false, tabs: &[], tab: 0 });
    }
    f(&PageView { title: &title, groups: &groups, popup: None, picker: None, element: "", has_text: false, tabs: &[], tab: 0 })
}

/// The id of the card `id` names, a mod or an effect.
#[must_use]
pub fn card_id(id: &str) -> Option<&'static str> {
    MODS.iter().map(|m| m.0).chain(EFFECT_CARDS.iter().map(|c| c.0)).find(|card| *card == id)
}

pub fn cards<'a>(settings: &'a Settings, state: &'a PanelState) -> Vec<Card<'a>> {
    let names = names();
    let icon_names = card_icons();
    let open = open_ids();
    MODS.iter()
        .enumerate()
        .map(|(i, &(id, lower, category))| Card {
            id,
            name: if id == "gp_glass_on" { "Overlay Tweaks" } else { names.get(i).copied().filter(|name| !name.is_empty()).unwrap_or(lower) },
            category: CATEGORIES[usize::from(category).min(CATEGORIES.len() - 1)],
            on: matches!(crate::panel::value(settings, state, id), Value::Toggle(true)),
            favorite: settings.favorites.iter().any(|f| f == id),
            hidden: settings.hidden_mods.iter().any(|h| h == id),
            icon: icon_names.get(i).copied().unwrap_or(""),
            open: open.get(i).map_or("", String::as_str),
        })
        .chain(EFFECT_CARDS.iter().zip(EFFECT_OPEN).map(|(&(id, name), open)| Card {
            id,
            name,
            category: CATEGORIES[1],
            on: matches!(settings.effects.value(id), Some(Value::Toggle(true))),
            favorite: settings.favorites.iter().any(|f| f == id),
            hidden: settings.hidden_mods.iter().any(|h| h == id),
            icon: "",
            open,
        }))
        .collect()
}

/// The pages the sidebar lists, as `(tab, title)`, in groups: where the sidebar goes when a page is open.
const SIDEBAR: [(&str, &[(usize, &str)]); 2] = [
    ("Mods and options", &[(0, "Mods"), (17, "Waypoints"), (7, "Profiles"), (26, "Sharing")]),
    ("Menu", &[(6, "General"), (8, "Credits")]),
];

use vantage_gui::{
    icon_art::Art,
    icons::Glyph,
};

/// The first number of the sidebar entries that no tab backs: the toolkit draws those pages itself.
pub const VIRTUAL_BASE: usize = 100;
/// The sidebar entry that opens the Mods page filtered to the HUD elements, where each is placed and styled.
pub const EDIT_HUD: usize = 100;
const KEYBINDS: usize = 101;
const SCREENSHOTS: usize = 102;
pub const THEMES: usize = 103;
const WARDROBE: usize = 104;
const PREFERENCES: usize = 105;
const CHANGELOG: usize = 106;
/// The page of screen effects (fog, damage tint, motion blur).
pub const EFFECTS: usize = 107;
/// The Profiles page: a card for each saved setup.
pub const PROFILES: usize = 108;

/// A sidebar entry as `(target, title, icon, active)`: a tab number, or a number from `VIRTUAL_BASE` up.
pub type GuiEntry = (usize, &'static str, Glyph, bool);

/// The toolkit's sidebar: each group's heading (empty for none) and entries, with the page open for `tab` (or
/// the toolkit's own page `virt`) lit.
#[must_use]
pub fn gui_sidebar(tab: usize, virt: Option<usize>) -> Vec<(&'static str, Vec<GuiEntry>)> {
    let on = |target: usize| virt.map_or(target == tab, |v| v == target);
    let entry = |target: usize, title: &'static str, icon: Glyph| (target, title, icon, on(target));
    vec![
        ("", vec![entry(EDIT_HUD, "Edit HUD", Art::Hud.into())]),
        (
            "Mods and options",
            vec![
                entry(0, "Mods", Art::Settings.into()),
                entry(PROFILES, "Profiles", Art::Profiles.into()),
                entry(KEYBINDS, "Keybinds", Art::Keyboard.into()),
                entry(SCREENSHOTS, "Screenshots", Glyph::Line("camera")),
                entry(17, "Waypoints", Glyph::Line("map-pin")),
                entry(26, "Sharing", Art::Cloud.into()),
            ],
        ),
        (
            "Personalization",
            vec![entry(THEMES, "Themes", Art::Paintbrush.into()), entry(WARDROBE, "Wardrobe", Glyph::Line("sparkle")), entry(PREFERENCES, "Preferences", Art::Cog.into())],
        ),
        ("Vantage", vec![entry(CHANGELOG, "Changelog", Art::Refresh.into()), entry(8, "Credits", Art::Star.into())]),
    ]
}

/// The Effects page: a section for each effect, its switch first.
fn effects_view<R>(settings: &Settings, state: &PanelState, only: Option<usize>, f: &mut dyn FnMut(&PageView<'_>) -> R) -> R {
    use crate::effects::{CONTROLS as FX, Kind as FxKind};
    let defaults = Settings::default();
    // A choice opens its list of values on press, so its control is declared under its own id.
    let ids: Vec<String> = FX.iter().map(|c| if matches!(c.kind, FxKind::Choice) { format!("choose_{}", c.id) } else { c.id.to_owned() }).collect();
    let opts: Vec<Opt<'_>> = FX
        .iter()
        .zip(&ids)
        .map(|(c, id)| {
            let value = settings.effects.value(c.id).unwrap_or(Value::Toggle(false));
            let changed = !same(&value, &defaults.effects.value(c.id).unwrap_or(Value::Toggle(false)));
            let kind = match value {
                Value::Toggle(on) => options::Kind::Toggle { on },
                Value::Slider(v, min, max, step) => options::Kind::Slider { value: v as f32, min: min as f32, max: max as f32, step: step as f32 },
                Value::Choice(selected, names) => options::Kind::Choice { options: names, selected: selected.min(names.len().saturating_sub(1)) },
                _ => options::Kind::Info,
            };
            Opt { id, label: c.label, help: (!c.help.is_empty()).then_some(c.help), kind, changed }
        })
        .collect();
    let mut groups: Vec<Group<'_>> = Vec::new();
    let mut start = 0;
    // An effect's own page ends with a button that puts its settings back to their defaults.
    let reset_id = only.map(|n| format!("fx_reset_{n}"));
    let reset_opt: Vec<Opt<'_>> = reset_id.iter().map(|id| Opt { id, label: "Reset to defaults", help: Some("Puts this effect's settings back to how they start. Its switch stays as it is."), kind: options::Kind::Button { label: "Reset" }, changed: false }).collect();
    for end in 1..=FX.len() {
        if end == FX.len() || FX[end].section != FX[start].section {
            // An effect's own page lists its section alone.
            if only.is_none_or(|n| FX[start].section == EFFECT_CARDS[n].1) {
                groups.push(Group { title: FX[start].section, collapsed: state.section_collapsed(EFFECTS, &options::group_id(FX[start].section), false), options: &opts[start..end] });
            }
            start = end;
        }
    }
    if !reset_opt.is_empty() {
        groups.push(Group { title: "Defaults", collapsed: false, options: &reset_opt });
    }
    let popup = state.open_choice().and_then(|id| match crate::panel::value(settings, state, id) {
        Value::Choice(selected, names) => Some(options::Popup { title: "Colour", options: names, selected: selected.min(names.len().saturating_sub(1)) }),
        _ => None,
    });
    let title = only.map_or("Effects", |n| EFFECT_CARDS[n].1);
    f(&PageView { title, groups: &groups, popup: popup.as_ref(), picker: None, element: "", has_text: false, tabs: &[], tab: 0 })
}

/// Whether an option can be changed right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    /// Drawn and usable.
    Shown,
    /// Drawn dimmed and not usable, because the switch it depends on is off.
    Disabled,
}

/// Options that only matter while a switch is on: each is (option, the switch it depends on).
const DEPENDS_ON: &[(&str, &str)] = &[
    ("reach_highlight_color", "reach_highlight"),
    ("sat_hunger", "sat_overlay"),
    ("sat_potential", "sat_overlay"),
    ("sat_inverse", "sat_overlay"),
    ("sat_color", "sat_overlay"),
    ("potion_color_name", "potion_formatted"),
    ("potion_color_info", "potion_formatted"),
    ("fx_fog_start", "fx_fog_on"),
    ("fx_fog_end", "fx_fog_on"),
    ("fx_fog_strength", "fx_fog_on"),
    ("fx_fog_color", "fx_fog_on"),
    ("fx_tint_strength", "fx_tint_on"),
    ("fx_tint_color", "fx_tint_on"),
    ("fx_blur_strength", "fx_blur_on"),
    ("fx_vig_strength", "fx_vig_on"),
    ("fx_vig_size", "fx_vig_on"),
    ("fx_vig_color", "fx_vig_on"),
    ("fx_grade_sat", "fx_grade_on"),
    ("fx_grade_contrast", "fx_grade_on"),
    ("fx_grade_bright", "fx_grade_on"),
    ("fx_sky_strength", "fx_sky_on"),
    ("fx_sky_top", "fx_sky_on"),
    ("fx_sky_bottom", "fx_sky_on"),
    ("fx_snd_steps", "fx_snd_on"),
    ("fx_snd_weather", "fx_snd_on"),
    ("fx_snd_mobs", "fx_snd_on"),
    ("fx_snd_hurt", "fx_snd_on"),
    ("fx_snd_cave", "fx_snd_on"),
    ("fx_nick_self", "fx_nick_on"),
    ("fx_nick_others", "fx_nick_on"),
    ("fx_tab_mode", "fx_tab_on"),
    ("fx_tab_limit", "fx_tab_on"),
    ("fx_tab_anim", "fx_tab_on"),
    ("fx_tab_anim_ms", "fx_tab_on"),
    ("fx_tab_shadow", "fx_tab_on"),
    ("fx_tab_self_top", "fx_tab_on"),
    ("fx_tab_head", "fx_tab_on"),
    ("fx_tab_hat", "fx_tab_on"),
    ("fx_tab_ping", "fx_tab_on"),
    ("fx_tab_health", "fx_tab_on"),
    ("fx_tab_distance", "fx_tab_on"),
    ("fx_tab_widget_opacity", "fx_tab_on"),
    ("fx_tab_widget_color", "fx_tab_on"),
    ("fx_tab_body_opacity", "fx_tab_on"),
    ("fx_tab_body_on", "fx_tab_on"),
    ("fx_tab_rounded", "fx_tab_on"),
    ("fx_tab_body_color", "fx_tab_on"),
    ("fx_tab_name_color", "fx_tab_on"),
    ("fx_tab_ping_style", "fx_tab_on"),
    ("fx_tab_row_round", "fx_tab_on"),
    ("fx_tab_body_round", "fx_tab_on"),
    ("fx_tab_row_height", "fx_tab_on"),
    ("fx_tab_row_gap", "fx_tab_on"),
    ("fx_tab_col_gap", "fx_tab_on"),
];

/// Whether option `id` is usable, from the switch it depends on.
#[must_use]
pub fn display(settings: &Settings, state: &PanelState, id: &str) -> Display {
    let id = id.strip_prefix("choose_").unwrap_or(id);
    let Some((_, parent)) = DEPENDS_ON.iter().find(|(child, _)| *child == id) else { return Display::Shown };
    if matches!(crate::panel::value(settings, state, parent), Value::Toggle(false)) { Display::Disabled } else { Display::Shown }
}

/// A page the toolkit draws that no tab backs (Keybinds and Preferences split the General tab's groups).
pub fn with_virtual<R>(settings: &Settings, state: &PanelState, page: usize, f: &mut dyn FnMut(&PageView<'_>) -> R) -> R {
    if page == EFFECTS {
        return effects_view(settings, state, None, f);
    }
    if page == SEARCH {
        return search_view(settings, state, f);
    }
    if (EFFECT_PAGE..EFFECT_PAGE + EFFECT_CARDS.len()).contains(&page) {
        return effects_view(settings, state, Some(page - EFFECT_PAGE), f);
    }
    if page == PROFILES {
        return f(&PageView { title: "Profiles", groups: &[], popup: None, picker: None, element: "", has_text: false, tabs: &[], tab: 0 });
    }
    if page == KEYBINDS || page == PREFERENCES {
        let prefs = page == PREFERENCES;
        return with_page(settings, state, KEYBINDS_PAGE, &mut |view| {
            if !prefs {
                let kept: Vec<Group<'_>> = view.groups.iter().copied().filter(|g| g.title != APPEARANCE && g.title != MENU_SECTION).collect();
                return f(&PageView { title: "Keybinds", groups: &kept, popup: view.popup, picker: view.picker, element: "", has_text: view.has_text, tabs: &[], tab: 0 });
            }
            // Preferences: how the menu and the client behave, from the General page's own sections and the menu blur's
            // look, which every player sets once.
            with_page(settings, state, MENU_BLUR_PAGE, &mut |blur| {
                let general = view.groups.iter().copied().filter(|g| g.title == "General" || g.title == MENU_SECTION);
                let kept: Vec<Group<'_>> = general.chain(blur.groups.iter().copied().filter(|g| !g.options.is_empty())).collect();
                f(&PageView { title: "Preferences", groups: &kept, popup: view.popup, picker: view.picker, element: "", has_text: view.has_text, tabs: &[], tab: 0 })
            })
        });
    }
    let info = |label: &'static str| Opt { id: "note", label, help: None, kind: options::Kind::Info, changed: false };
    let (title, group, lines): (&str, &str, &[&'static str]) = match page {
        SCREENSHOTS => ("Screenshots", "Screenshots", &["Screenshots are saved to the game's screenshots folder.", "A browser for them is not part of this menu yet."]),
        WARDROBE => ("Wardrobe", "Cosmetics", &["Cosmetics are part of your Cinnabar account.", "Choosing and previewing them here is not available yet."]),
        _ => ("Changelog", "Releases", &["Release notes are published with each release on GitHub."]),
    };
    let theme = Opt {
        id: "menu_light",
        label: "Light theme",
        help: Some("Switch the menu between its dark and light looks."),
        kind: options::Kind::Toggle { on: settings.menu_light },
        changed: settings.menu_light,
    };
    let rows: Vec<Opt<'_>> = if page == THEMES { vec![theme] } else { lines.iter().map(|l| info(l)).collect() };
    let (title, group) = if page == THEMES { ("Themes", "Theme") } else { (title, group) };
    f(&PageView { title, groups: &[Group { title: group, collapsed: false, options: &rows }], popup: None, picker: None, element: "", has_text: false, tabs: &[], tab: 0 })
}

/// The sidebar entries, each pressing its old tab button, with `active` lit. While an element's Style or
/// Layout page is open a last group switches between the two.
fn entries(active: usize) -> Vec<Vec<Entry<'static>>> {
    let mut groups: Vec<Vec<Entry<'static>>> = SIDEBAR
        .iter()
        .map(|(_, pages)| {
            pages
                .iter()
                .map(|&(tab, title)| Entry { id: TAB_IDS[tab], title, icon: icon_of(tab), active: tab == active })
                .collect()
        })
        .collect();
    if matches!(active, 1 | 2) {
        groups.push(vec![
            Entry { id: TAB_IDS[2], title: "Style", icon: icons::PALETTE, active: active == 2 },
            Entry { id: TAB_IDS[1], title: "Layout", icon: icons::GRID_3X3, active: active == 1 },
        ]);
    }
    groups
}

/// A page's sidebar icon.
fn icon_of(tab: usize) -> &'static str {
    match tab {
        0 => icons::LAYERS,
        6 => icons::SETTINGS,
        7 => icons::PACKAGE,
        8 => icons::HEART,
        17 => icons::MAP_PIN,
        26 => icons::CLOUD,
        _ => "",
    }
}

/// `tab_<n>` for each page, as static text.
const TAB_IDS: [&str; 27] = [
    "tab_0", "tab_1", "tab_2", "tab_3", "tab_4", "tab_5", "tab_6", "tab_7", "tab_8", "tab_9", "tab_10", "tab_11", "tab_12",
    "tab_13", "tab_14", "tab_15", "tab_16", "tab_17", "tab_18", "tab_19", "tab_20", "tab_21", "tab_22", "tab_23", "tab_24",
    "tab_25", "tab_26",
];

/// The filter the Mods grid's chip number selects (see `PanelState::grid_filter`).
fn filter_of(number: usize) -> Filter<'static> {
    match number {
        1 => Filter::Enabled,
        2..=4 => Filter::Category(CATEGORIES[number - 2]),
        5 => Filter::Favorites,
        6 => Filter::Hidden,
        _ => Filter::All,
    }
}

/// The chip number a filter is pressed as: the old menu's `flt_<n>` ids.
fn chip_number(filter: Filter<'_>) -> usize {
    match filter {
        Filter::Enabled => 1,
        Filter::Category(name) => CATEGORIES.iter().position(|c| *c == name).map_or(0, |i| i + 2),
        Filter::Favorites => 5,
        Filter::Hidden => 6,
        Filter::All => 0,
    }
}

/// The sort the Mods grid's sort number selects.
fn sort_of(number: usize) -> Sort {
    match number {
        1 => Sort::Name,
        2 => Sort::EnabledFirst,
        _ => Sort::Default,
    }
}

/// The sidebar for the open page: each group's heading and entries as `(button id, title, icon, active)`.
#[must_use]
pub fn sidebar(active: usize) -> Vec<(&'static str, Vec<(&'static str, &'static str, &'static str, bool)>)> {
    entries(active)
        .into_iter()
        .enumerate()
        .map(|(i, list)| (SIDEBAR.get(i).map_or("", |group| group.0), list.into_iter().map(|e| (e.id, e.title, e.icon, e.active)).collect()))
        .collect()
}

/// What the Mods grid shows now: every card, the indices of those shown in order, the filter chips as
/// `(label, number)` with the active one's number, and the sort in use.
#[must_use]
pub fn grid<'a>(settings: &'a Settings, panel_state: &'a PanelState) -> (Vec<Card<'a>>, Vec<usize>, Vec<(&'static str, usize)>, usize, usize) {
    let cards = cards(settings, panel_state);
    let custom = crate::panel::custom_ranks(settings);
    let filter: Filter<'static> = filter_of(panel_state.grid_filter());
    let state = State { filter, sort: sort_of(panel_state.grid_sort()), query: panel_state.search_text(), custom: &custom };
    // The menu blur is a Preferences setting, not a mod of its own.
    let order: Vec<usize> = mods::visible(&cards, &state).into_iter().filter(|&i| cards[i].id != "gp_blur_on").collect();
    let mut chips: Vec<(&'static str, usize)> = mods::chips(&cards, &CATEGORIES, filter).iter().map(|c| (c.label, chip_number(c.filter))).collect();
    // Typing in the search also offers the options of every mod that match it.
    if !panel_state.search_text().trim().is_empty() {
        chips.push(("Search options", SEARCH_CHIP));
    }
    (cards, order, chips, panel_state.grid_filter(), panel_state.grid_sort())
}

/// Whether the Mods page is drawn by the Vantage GUI toolkit (`gui.rs`) rather than as a JSON document.

/// The panel the HUD editor's chrome draws in while elements are moved: the same scene node as the pages, with the
/// world left clear (no blur, dimming or desaturation) and nothing in it that takes a press: the toolkit reads the pointer
/// itself, and a press anywhere else reaches the HUD layer.
#[must_use]
pub fn editor_panel() -> String {
    let clear = Backdrop { blur: 0.0, brightness: 1.0, saturation: 1.0 };
    serde_json::json!({
        "reference_size": vantage_ui::shell::reference_size(),
        "fill": true,
        // The elements being edited stay on the screen under the editor's chrome.
        "show_gameplay_hud": true,
        "controls": [],
        "surface": {
            "screen": "vantage.scene",
            "document": serde_json::json!({
                "namespace": "vantage",
                "scene": {"type": "panel", "size": ["100%", "100%"], "controls": [
                    {"draw": {"type": "custom", "renderer": "vantage_scene", "size": ["100%", "100%"]}},
                    {"head": {"type": "image", "texture": "", "size": [1, 1], "alpha": 0.0,
                        "bindings": [{"binding_name": "#menu_player_head", "binding_name_override": "#texture"}]}},
                ]},
            }).to_string(),
            "bindings": clear.bindings(),
            "transitions": vantage_ui::shell::Backdrop::transitions(),
        },
    })
    .to_string()
}

/// The panel the toolkit's pages draw in: one node the host paints the published scene into, sized to fit the
/// screen like the JSON pages are.
#[must_use]
pub fn scene_panel(settings: &Settings, state: &PanelState, tab: usize) -> String {
    let (search_id, search_value) = if tab == MODS_PAGE { ("module_search", state.search_text()) } else { ("opt_search", state.option_query()) };
    // The search pill is a transparent button over the painted one that opens the host's text editor.
    let [ww, wh] = vantage_ui::shell::window_px();
    let pill = crate::gui::search_rect();
    let offset = [pill.x + pill.w / 2.0 - ww / 2.0, pill.y + pill.h / 2.0 - wh / 2.0];
    serde_json::json!({
        "reference_size": vantage_ui::shell::reference_size(),
        "fill": true,
        // While a key is being bound the host leaves Escape to the menu's capture instead of closing it.
        "capture_key": state.binding_id().is_some(),
        "controls": [{"kind": "text", "id": search_id, "label": "Search", "value": search_value, "max_chars": 48, "live": true}],
        "surface": {
            "screen": "vantage.scene",
            "document": serde_json::json!({
                "namespace": "vantage",
                "scene": {"type": "panel", "size": ["100%", "100%"], "controls": [
                    {"draw": {"type": "custom", "renderer": "vantage_scene", "size": ["100%", "100%"]}},
                    // Names the menu's head image so the atlas keeps it placed for the scene to draw.
                    {"head": {"type": "image", "texture": "", "size": [1, 1], "alpha": 0.0,
                        "bindings": [{"binding_name": "#menu_player_head", "binding_name_override": "#texture"}]}},
                    {"search": {"type": "button", "size": [pill.w, pill.h], "offset": offset, "anchor_from": "center", "anchor_to": "center",
                        "controls": [],
                        "button_mappings": [{"from_button_id": "button.menu_select", "to_button_id": "mod.edit:0", "mapping_type": "pressed"}]}}
                ]},
            }).to_string(),
            "bindings": backdrop(settings).bindings(),
            "transitions": vantage_ui::shell::Backdrop::transitions(),
        },
    })
    .to_string()
}

/// How many matching option names a result lists before it says there are more.
const RESULT_NAMES: usize = 3;

/// The Waypoints page.
const WAYPOINTS_PAGE: usize = 17;

/// The Waypoints page: the view buttons, each waypoint's switch, Edit and Delete, and the editor's fields.
/// Builds the Waypoints page and hands it to `f`.
fn waypoints_view<'a, R>(settings: &'a Settings, state: &'a PanelState, f: &mut dyn FnMut(&PageView<'_>) -> R) -> R {
    use crate::menu::Value as V;
    let wp = &state.wp;
    // Before the page has been synced with the world its texts are empty, which a control label may not be.
    let or = |text: &'a str, fallback: &'static str| if text.is_empty() { fallback } else { text };
    let value = |id: &str| crate::panel::value(settings, state, id);
    // The ids of the waypoint rows' controls, kept so each Opt can borrow its own.
    let ids: Vec<[String; 3]> = (0..wp.rows.len()).map(|n| [format!("wp_vis_{n}"), format!("wp_edit_{n}"), format!("wp_del_{n}")]).collect();
    let labels: Vec<[String; 2]> = wp.rows.iter().map(|row| [format!("Edit {}", row.name), format!("Delete {}", row.name)]).collect();
    let mut list: Vec<Opt<'_>> = Vec::new();
    for (n, row) in wp.rows.iter().enumerate() {
        list.push(Opt { id: &ids[n][0], label: &row.name, help: Some(&row.pos), kind: options::Kind::Toggle { on: row.visible }, changed: false });
        list.push(Opt { id: &ids[n][1], label: &labels[n][0], help: None, kind: options::Kind::Button { label: "Edit" }, changed: false });
        list.push(Opt { id: &ids[n][2], label: &labels[n][1], help: None, kind: options::Kind::Button { label: "Delete" }, changed: false });
    }
    if list.is_empty() {
        list.push(Opt { id: "wp_empty", label: or(&wp.info, "No waypoints here yet."), help: None, kind: options::Kind::Info, changed: false });
    }
    let button = |id: &'static str, label: &'static str, shown: &'a str| Opt { id, label, help: None, kind: options::Kind::Button { label: shown }, changed: false };
    let view = [
        button("wp_fdim", "Show", or(&wp.dim_label, "Show: Here")),
        button("wp_fsort", "Sort", or(&wp.sort_label, "Sort: Nearest")),
        button("wp_fgroup", "Group", or(&wp.group_label, "Group: All")),
    ];
    let text = |id: &'static str, label: &'static str, shown: &'a str| Opt { id, label, help: None, kind: options::Kind::Text { value: shown }, changed: false };
    let mut editor = vec![
        text("wp_name", "Name", &wp.name),
        text("wp_x", "X", &wp.x),
        text("wp_y", "Y", &wp.y),
        text("wp_z", "Z", &wp.z),
        text("wp_group", "Group", &wp.group),
    ];
    if let V::Choice(selected, names) = value("gp_wp_edit_color") {
        editor.push(Opt { id: "choose_gp_wp_edit_color", label: "Colour", help: None, kind: options::Kind::Choice { options: names, selected }, changed: false });
    }
    let status = if wp.error.is_empty() { wp.info.as_str() } else { wp.error.as_str() };
    editor.push(Opt { id: "wp_status", label: "Status", help: Some(status), kind: options::Kind::Info, changed: false });
    editor.push(button("wp_save", "Save", "Save"));
    editor.push(button("wp_cancel", "Cancel", "Cancel"));
    editor.push(button("wp_undo", "Undo", or(&wp.undo_label, "Nothing to undo")));
    let confirm = Opt { id: "gp_wp_confirm", label: "Confirm waypoint deletion", help: None, kind: options::Kind::Toggle { on: matches!(value("gp_wp_confirm"), V::Toggle(true)) }, changed: false };
    editor.push(confirm);
    editor.push(Opt { id: "gp_wp_chat", label: "Add from chat", help: Some("Makes coordinates in a chat message clickable: a click marks them as a waypoint."), kind: options::Kind::Toggle { on: matches!(value("gp_wp_chat"), V::Toggle(true)) }, changed: false });
    let groups = [
        Group { title: "View", collapsed: false, options: &view },
        Group { title: "Your waypoints", collapsed: false, options: &list },
        Group { title: or(&wp.mode, "Add waypoint"), collapsed: false, options: &editor },
    ];
    let matched = options::search(&groups, state.option_query());
    let shown = options::groups_of(&matched);
    let open = state.open_choice().and_then(|id| match crate::panel::value(settings, state, id) {
        V::Choice(selected, names) => Some(options::Popup { title: "Colour", options: names, selected: selected.min(names.len().saturating_sub(1)) }),
        _ => None,
    });
    // A waypoint's colour picker is drawn in the page too.
    let picker = state.picker_view().map(|(title, hsv, opacity, hex)| picker_data(settings, title, hsv, opacity, hex, u32::from_str_radix(hex, 16).unwrap_or(0), None));
    f(&PageView { title: "Waypoints", groups: &shown, popup: open.as_ref(), picker: picker.as_ref(), element: "", has_text: true, tabs: &[], tab: 0 })
}

/// The Credits page.
const CREDITS_PAGE: usize = 8;

/// The credits, as sections of lines. The licence notices and attributions are kept as the project states them.
/// The longest credit line one row holds.
const CREDIT_LINE: usize = 100;
const CREDITS: [(&str, &[&str]); 3] = [
    ("Vantage", &["Made by Crawl, with Claude AI.", "HUD elements, world tools and screen effects, each placed and styled on its own."]),
    (
        "Based on",
        &[
            "Technic Tweaks by Emil Chill (MIT licence).",
            "Zoomify by isXander, ported by Emil Chill (LGPL-3.0-or-later).",
            "Many thanks to Emil Chill for the original mods and menu kit.",
        ],
    ),
    ("Inspired by", &["OneClient and Polyfrost: the menu, the HUD editor and the profiles.", "Vantage is not affiliated with OneClient or Polyfrost."]),
];

/// Builds the Credits page and hands it to `f`.
fn credits_view<R>(state: &PanelState, f: &mut dyn FnMut(&PageView<'_>) -> R) -> R {
    let opts: Vec<Vec<Opt<'_>>> = CREDITS
        .iter()
        .map(|(_, lines)| lines.iter().map(|line| Opt { id: "credit", label: line, help: None, kind: options::Kind::Info, changed: false }).collect())
        .collect();
    let groups: Vec<Group<'_>> = CREDITS.iter().zip(&opts).map(|((title, _), opts)| Group { title, collapsed: false, options: opts }).collect();
    let matched = options::search(&groups, state.option_query());
    let shown = options::groups_of(&matched);
    f(&PageView { title: "Credits", groups: &shown, popup: None, picker: None, element: "", has_text: false, tabs: &[], tab: 0 })
}

/// The settings pages the redesign has rebuilt, by tab. The others keep their old design until they are.
const CONVERTED: [usize; 24] = [1, 2, 7, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14, 15, 16, 18, 19, 20, 21, 22, 23, 24, 25, 26];

/// Whether the redesign draws this tab (the Mods grid and the rebuilt settings pages).
#[must_use]
pub fn handles(tab: usize) -> bool {
    tab == MODS_PAGE || tab == CREDITS_PAGE || tab == WAYPOINTS_PAGE || CONVERTED.contains(&tab)
}

/// The page for the open tab.
#[must_use]
pub fn page(settings: &Settings, state: &PanelState) -> String {
    scene_panel(settings, state, state.tab_number())
}

/// The controls a page's baked document presses, in the order it first mentions them, as indices into `CONTROLS`.
fn referenced(document: usize) -> Vec<usize> {
    let mut text = String::new();
    crate::menu::push_document(&mut text, document);
    let mut found: Vec<usize> = Vec::new();
    for marker in ["mod.control:", "mod.axis:", "mod.drag_axis:", "mod.edit:"] {
        let mut from = 0;
        while let Some(at) = text[from..].find(marker) {
            let start = from + at + marker.len();
            let digits: String = text[start..].chars().take_while(char::is_ascii_digit).collect();
            from = start;
            if let Some(global) = digits.parse::<usize>().ok().and_then(|local| DOC_CONTROLS[document].get(local)) {
                found.push(usize::from(*global));
            }
        }
    }
    // First mention first: the document lists a page top to bottom.
    let mut order: Vec<usize> = Vec::new();
    for index in found {
        if !order.contains(&index) {
            order.push(index);
        }
    }
    order
}

/// Whether `id` is the menu's own furniture on page `tab`, so it is not listed as an option there. The
/// Profiles page (the old Config page) is made of the `cfg_` controls, which are its options.
fn is_furniture(tab: usize, id: &str) -> bool {
    is_chrome(id) && !(tab == 7 && id.starts_with("cfg_")) && !(tab == LAYOUT_PAGE && id == "move")
}

/// Controls that are the menu's own furniture (tabs, setups, the HUD mover, popups), not options of a page.
fn is_chrome(id: &str) -> bool {
    const PREFIXES: [&str; 21] = [
        "tab_", "cfg_", "move", "reset_", "edit_", "ed_", "cf_", "dd_", "hex_", "cap_", "cp_", "toast_", "opt_", "lay_", "card_",
        "flt_", "fav_", "hide_", "move_", "pk_", "sort",
    ];
    PREFIXES.iter().any(|prefix| id.starts_with(prefix)) || id == "module_search"
}

/// The mod whose settings page is `tab`: its switch id, when a card's settings button opens that tab.
pub(crate) fn mod_of_tab(tab: usize) -> Option<&'static str> {
    let wanted = TAB_IDS.get(tab)?;
    open_ids().iter().position(|id| id == wanted).map(|i| MODS[i].0)
}

/// One option of a page: the control's id, its label and how it is edited, from the old tables and the settings.
struct Row<'a> {
    id: &'static str,
    label: &'static str,
    value: Value<'a>,
    changed: bool,
    /// The section the row sits in when the page's own table does not say (the General page's keybinds).
    section: Option<&'static str>,
}

/// Whether two values are the same setting.
fn same(a: &Value<'_>, b: &Value<'_>) -> bool {
    match (a, b) {
        (Value::Toggle(a), Value::Toggle(b)) => a == b,
        (Value::Slider(a, ..), Value::Slider(b, ..)) => (a - b).abs() < 1.0e-9,
        (Value::Choice(a, _), Value::Choice(b, _)) => a == b,
        (Value::Key(a), Value::Key(b)) => a == b,
        _ => true,
    }
}

/// The rows of `tab`'s page: the mod's own switch first, when the page belongs to one mod, then the
/// options its old page showed.
fn rows<'a>(settings: &'a Settings, state: &'a PanelState, defaults: &'a Settings, tab: usize) -> Vec<Row<'a>> {
    let switch = mod_of_tab(tab).map(|id| Row {
        id,
        // Overlay Tweaks will hold a switch for each overlay: its first is Glass.
        label: if tab == GLASS_PAGE { "Glass" } else { "Enabled" },
        value: crate::panel::value(settings, state, id),
        changed: false,
        section: None,
    });
    let mut all: Vec<Row<'a>> = switch
        .into_iter()
        .chain((tab == ZOOM_PAGE).then(|| {
            let value = crate::panel::value(settings, state, "zoom_key");
            let changed = !same(&value, &crate::panel::value(defaults, state, "zoom_key"));
            Row { id: "zoom_key", label: "Zoom key", value, changed, section: None }
        }))
        .chain(rows_of(settings, state, defaults, tab))
        .collect();
    if tab == ZOOM_PAGE {
        insert_zoom_rows(&mut all, settings, state, defaults);
    }
    all.into_iter()
        .chain((tab == WEATHER_PAGE).then(|| fog_rows(settings, state, defaults)).into_iter().flatten())
        .chain((tab == KEYBINDS_PAGE).then(|| appearance_row(settings, state, defaults)))
        .chain((tab == KEYBINDS_PAGE).then(|| preference_rows(settings, state, defaults)).into_iter().flatten())
        .chain((tab == KEYBINDS_PAGE).then(|| keybind_rows(settings, state, defaults)).into_iter().flatten())
        .collect()
}

/// The Zoom page's options the old page's document never had: the wheel switch beside the step keys and the
/// secondary zoom's own section above the presets. `(id, label, the row it goes before)`.
const ZOOM_EXTRA: [(&str, &str, &str); 12] = [
    ("zoom_hand", "Affect hand FOV", "zoom_scroll"),
    ("zoom_bob", "Relative view bobbing", "zoom_p_default"),
    ("zoom_cine", "Cinematic camera", "zoom_p_default"),
    ("zoom_spy_zoom", "Spyglass zoom", "zoom_p_default"),
    ("zoom_spy_overlay", "Spyglass overlay", "zoom_p_default"),
    ("zoom_spy_sound", "Spyglass sound", "zoom_p_default"),
    ("zoom_scroll", "Scroll wheel", "zoom_steps"),
    ("zoom_sec_key", "Secondary zoom key", "zoom_p_default"),
    ("zoom_sec_amount", "Secondary zoom (x)", "zoom_p_default"),
    ("zoom_sec_in", "Secondary in time (s)", "zoom_p_default"),
    ("zoom_sec_out", "Secondary out time (s)", "zoom_p_default"),
    ("zoom_sec_hud", "Hide HUD while zoomed", "zoom_p_default"),
];

/// Whether `id` is one of [`ZOOM_EXTRA`].
pub(crate) fn is_zoom_extra(id: &str) -> bool {
    ZOOM_EXTRA.iter().any(|(extra, ..)| *extra == id)
}

/// Puts [`ZOOM_EXTRA`] into the Zoom page's rows, each before the row it names (at the end when that is not there).
fn insert_zoom_rows<'a>(all: &mut Vec<Row<'a>>, settings: &'a Settings, state: &'a PanelState, defaults: &'a Settings) {
    for (id, label, before) in ZOOM_EXTRA {
        let value = crate::panel::value(settings, state, id);
        let changed = !same(&value, &crate::panel::value(defaults, state, id));
        let at = all.iter().position(|row| row.id == before).unwrap_or(all.len());
        all.insert(at, Row { id, label, value, changed, section: None });
    }
}

/// The fog's options, which sit under the Weather changer: its switch, distances, thickness and colour.
fn fog_rows<'a>(settings: &'a Settings, state: &'a PanelState, defaults: &'a Settings) -> Vec<Row<'a>> {
    crate::effects::CONTROLS
        .iter()
        .filter(|c| c.section == "Fog")
        .map(|c| {
            let value = crate::panel::value(settings, state, c.id);
            let changed = !same(&value, &crate::panel::value(defaults, state, c.id));
            Row { id: c.id, label: c.label, value, changed, section: Some("Fog") }
        })
        .collect()
}

/// The Layout page.
const LAYOUT_PAGE: usize = 1;
/// The Zoom page.
const ZOOM_PAGE: usize = 4;
/// The Weather changer page, which also holds the fog.
const WEATHER_PAGE: usize = 12;
/// The Overlay Tweaks page.
const GLASS_PAGE: usize = 25;

/// The General page's theme switch.
fn appearance_row<'a>(settings: &'a Settings, state: &'a PanelState, defaults: &'a Settings) -> Row<'a> {
    let id = "menu_light";
    let value = crate::panel::value(settings, state, id);
    let changed = !same(&value, &crate::panel::value(defaults, state, id));
    Row { id, label: "Light theme", value, changed, section: Some(APPEARANCE) }
}

/// The section of the General page that holds it.
const APPEARANCE: &str = "Appearance";

/// The General page's menu preferences, in their own section.
const MENU_SECTION: &str = "Menu";

/// A row for each of the menu's own preferences.
fn preference_rows<'a>(settings: &'a Settings, state: &'a PanelState, defaults: &'a Settings) -> Vec<Row<'a>> {
    crate::menu_prefs::PREFS
        .iter()
        .map(|&(id, label, _)| {
            let value = crate::panel::value(settings, state, id);
            let changed = !same(&value, &crate::panel::value(defaults, state, id));
            Row { id, label, value, changed, section: Some(MENU_SECTION) }
        })
        .collect()
}

/// The menu's colours: the light palette when the setting asks for it.
pub(crate) fn palette(settings: &Settings) -> Palette {
    let mut p = if settings.menu_light { Palette::light() } else { Palette::dark() };
    if settings.menu_prefs.reduce_transparency {
        p.panel[3] = 1.0;
    }
    p
}

/// The Menu blur page, whose look settings Preferences lists.
const MENU_BLUR_PAGE: usize = 16;

/// The page that also lists every keybind of every mod, in a section of its own.
const KEYBINDS_PAGE: usize = 6;

/// The name of the page that lists each option among its own, keyed by option id: the first rebuilt page (in page order)
/// that has it. Worked out once for all options, as it reads every page's controls.
fn option_owners(state: &PanelState) -> std::collections::HashMap<&'static str, &'static str> {
    let mut owners = std::collections::HashMap::new();
    for tab in CONVERTED.iter().copied().filter(|tab| *tab != KEYBINDS_PAGE) {
        let Some(name) = TABS.get(tab).copied() else { continue };
        for index in referenced(crate::menu::document_index(tab, state.element().index())) {
            let (kind, id, _) = CONTROLS[index];
            if !is_furniture(tab, id) && matches!(kind, Kind::Toggle | Kind::Slider | Kind::Choice | Kind::Keybind | Kind::Button | Kind::Text) {
                owners.entry(id).or_insert(name);
            }
        }
    }
    // The zoom key is listed on the Zoom page too, and sits with the zoom's other keys.
    owners.insert("zoom_key", TABS[ZOOM_PAGE]);
    owners
}

/// The sections of keybinds no rebuilt page lists, in the order the Keybinds page shows them.
const KEY_CATEGORIES: [&str; 10] = ["Menu and zoom", "HUD elements", "World overlays", "Visuals", "Movement and combat", "Waypoints and markers", "Camera", "Chat and servers", "Stopwatch", "More keys"];

/// The section of a keybind that no rebuilt page lists, by what its mod does.
fn key_category(id: &str) -> &'static str {
    const OVERLAYS: [&str; 9] = ["key_borders", "key_subchunks", "key_slime_chunks", "key_guardians", "key_lights", "key_blaze", "key_hitboxes", "key_gp_bo_on", "key_gp_tnt_on"];
    const VISUALS: [&str; 10] = ["key_ch_on", "key_fullbright", "key_gp_time_on", "key_gp_weather_on", "key_gp_nametags", "key_gp_hit_on", "key_gp_blur_on", "key_gp_dmg_on", "key_gp_no_hurt_cam", "key_gp_glass_on"];
    const MOVEMENT: [&str; 8] = ["key_gp_toggle_sprint", "key_gp_toggle_sneak", "key_gp_always_sprint", "key_gp_cursor_center", "key_item_delay_fix", "key_gp_nocam_on", "key_gp_noswing_on", "key_gp_cpslim_on"];
    const WAYPOINTS: [&str; 2] = ["key_gp_wp_on", "key_gp_wp_hidden"];
    match id {
        _ if id.starts_with("key_hud_") || id == "key_waila_details" => KEY_CATEGORIES[1],
        _ if OVERLAYS.contains(&id) => KEY_CATEGORIES[2],
        _ if VISUALS.contains(&id) => KEY_CATEGORIES[3],
        _ if MOVEMENT.contains(&id) => KEY_CATEGORIES[4],
        _ if WAYPOINTS.contains(&id) || id.starts_with("key_wp_") || id.starts_with("key_mk_") || id == "key_gp_mk_on" => KEY_CATEGORIES[5],
        _ if id.starts_with("key_persp_") || id == "key_gp_persp_on" => KEY_CATEGORIES[6],
        _ if id.starts_with("key_th_") || id.starts_with("key_hive_") || id == "key_gp_th_on" || id == "key_gp_hive_on" => KEY_CATEGORIES[7],
        _ if id.starts_with("key_sw_") => KEY_CATEGORIES[8],
        _ if id == "menu_key" || id.starts_with("zoom_") => KEY_CATEGORIES[0],
        _ => KEY_CATEGORIES[9],
    }
}

/// Every keybind the menu has that the page does not already list: one row each, grouped by the page that owns it, or else by
/// what its mod does.
fn keybind_rows<'a>(settings: &'a Settings, state: &'a PanelState, defaults: &'a Settings) -> Vec<Row<'a>> {
    let listed: Vec<&str> = rows_of(settings, state, defaults, KEYBINDS_PAGE).map(|row| row.id).collect();
    let owners = option_owners(state);
    let mut rows: Vec<Row<'a>> = CONTROLS
        .iter()
        .filter(|(kind, id, _)| *kind == Kind::Keybind && !listed.contains(id) && !is_furniture(KEYBINDS_PAGE, id))
        .map(|&(_, id, label)| {
            let value = crate::panel::value(settings, state, id);
            let changed = !same(&value, &crate::panel::value(defaults, state, id));
            Row { id, label, value, changed, section: Some(owners.get(id).copied().unwrap_or_else(|| key_category(id))) }
        })
        .collect();
    // Rows of one owner sit together, owners in page order and then the categories in theirs.
    let order = |row: &Row<'_>| match row.section {
        Some(name) => match KEY_CATEGORIES.iter().position(|c| *c == name) {
            Some(at) => TABS.len() + at,
            None => TABS.iter().position(|t| *t == name).unwrap_or(usize::MAX - 1),
        },
        None => usize::MAX,
    };
    rows.sort_by_key(order);
    rows
}

/// For each row, the other keybinds that use the same key, as a line of help (none when it is alone on its key).
fn conflict_notes(rows: &[Row<'_>]) -> Vec<Option<String>> {
    fn key<'r>(row: &'r Row<'_>) -> Option<&'r str> {
        match row.value {
            Value::Key(key) if !key.is_empty() && key != "None" => Some(key),
            _ => None,
        }
    }
    rows.iter()
        .map(|row| {
            let mine = key(row)?;
            let others: Vec<&str> = rows.iter().filter(|other| other.id != row.id && key(other) == Some(mine)).map(|other| other.label).collect();
            (!others.is_empty()).then(|| format!("Also used by {}", others.join(", ")))
        })
        .collect()
}

/// Whether the switch `row` depends on is off, so the row is left out.
fn switched_off(settings: &Settings, state: &PanelState, id: &str) -> bool {
    DEPENDS
        .iter()
        .find(|(option, _)| *option == id)
        .is_some_and(|(_, switch)| matches!(crate::panel::value(settings, state, switch), Value::Toggle(false)))
}

/// Options that matter only while a switch above them is on: `(option, its switch)`. The page leaves them
/// out while the switch is off, as the reference menu does.
const DEPENDS: [(&str, &str); 15] = [
    ("chroma_speed", "chroma_on"),
    ("chroma_type", "chroma_on"),
    ("border_width", "box_border"),
    ("border_opacity", "box_border"),
    ("border_color", "box_border"),
    ("ch_dot_round", "ch_dot"),
    ("ch_target_scale", "ch_target"),
    ("ch_target_opacity", "ch_target"),
    ("ch_player_color", "ch_players"),
    ("ch_mob_color", "ch_mobs"),
    ("ch_weapon_shape", "ch_weapon"),
    ("ch_weapon_size", "ch_weapon"),
    ("ch_outline_color", "ch_outline"),
    ("ch_outline_width", "ch_outline"),
    ("ch_outline_round", "ch_outline"),
];

/// Titled sections of the busier pages: `(tab, [(the option a section starts at, its title)])`. A page not
/// listed is one section.
const SECTIONS: [(usize, &[(&str, &str)]); 15] = [
    (7, &[("cfg_slot_0", "Profiles"), ("cfg_name", "Selected profile"), ("cfg_export", "Share")]),
    (1, &[("pos_x", "Position"), ("scale", "Size"), ("armor_horizontal", "Armor"), ("show_chunk", "Chunk info")]),
    (2, &[("bg_color", "Box"), ("text_color", "Text"), ("labels", "Display"), ("chroma_on", "Chroma"), ("background", "Extras"), ("box_border", "Border")]),
    (4, &[("zoom_initial", "Amount"), ("zoom_step_in", "Scroll steps"), ("zoom_smooth", "Smoothing"), ("zoom_sens", "Controls"), ("zoom_spy_zoom", "Spyglass"), ("zoom_sec_key", "Secondary zoom"), ("zoom_p_default", "Presets")]),
    (5, &[("ch_shape", "Shape"), ("ch_dot", "Dot"), ("ch_target", "Targets"), ("ch_weapon", "Weapon"), ("ch_color", "Colour"), ("ch_outline", "Outline")]),
    (10, &[("hit_mode", "Colour")]),
    (13, &[("gp_name_no_bg", "Look"), ("gp_name_self", "Players")]),
    (14, &[("gp_hurt_strength", "Strength")]),
    (15, &[("gp_dmg_size", "Look")]),
    (16, &[("gp_blur", "Look")]),
    (20, &[("gp_bo_line", "Outline"), ("gp_bo_color", "Colour"), ("gp_bo_fill", "Fill")]),
    (21, &[("key_mk_place", "Keys"), ("gp_mk_middle", "Marker"), ("gp_mk_color", "Colours")]),
    (22, &[("key_th_key0", "Hotkey 1"), ("key_th_key1", "Hotkey 2"), ("key_th_key2", "Hotkey 3"), ("key_th_key3", "Hotkey 4")]),
    (23, &[("key_hive_rq", "Keys"), ("gp_hive_end", "Options")]),
    (24, &[("key_persp_free", "Freelook"), ("key_persp_behind", "Snaplook")]),
];

/// Tabs of the busier pages, for any mod page that wants them: `(page, [(tab, the sections it shows)])`. A section
/// no tab names, and the rows before the first titled section, belong to the first tab.
pub const PAGE_TABS: &[(usize, &[(&str, &[&str])])] = &[
    (ZOOM_PAGE, &[("Behavior", &[]), ("Controls", &["Controls"]), ("Secondary zoom", &["Secondary zoom"]), ("Misc", &["Presets"])]),
    (5, &[("Look", &[]), ("Targets", &["Targets", "Weapon"])]),
];

/// The tab names of `tab`'s page, if it has tabs.
fn tabs_of(tab: usize) -> Option<&'static [(&'static str, &'static [&'static str])]> {
    PAGE_TABS.iter().find(|(page, _)| *page == tab).map(|(_, tabs)| *tabs)
}

/// The tab a section belongs to.
fn tab_of_section(tabs: &[(&str, &[&str])], title: &str) -> usize {
    tabs.iter().position(|(_, sections)| sections.contains(&title)).unwrap_or(0)
}

/// The section title of every row of `rows`, in order: the last section start at or before it.
fn section_titles<'a>(tab: usize, rows: &[Row<'_>]) -> Vec<&'a str> {
    let starts: &[(&str, &str)] = SECTIONS.iter().find(|s| s.0 == tab).map_or(&[], |s| s.1);
    let mut current = "";
    rows.iter()
        .map(|row| {
            if let Some((_, title)) = starts.iter().find(|(id, _)| *id == row.id) {
                current = title;
            }
            if let Some(section) = row.section {
                return section;
            }
            current
        })
        .collect()
}

/// The options a page's old document pressed.
fn rows_of<'a>(settings: &'a Settings, state: &'a PanelState, defaults: &'a Settings, tab: usize) -> impl Iterator<Item = Row<'a>> {
    referenced(crate::menu::document_index(tab, state.element().index()))
        .into_iter()
        .filter_map(move |index| {
            let (kind, id, label) = CONTROLS[index];
            if is_furniture(tab, id) || !matches!(kind, Kind::Toggle | Kind::Slider | Kind::Choice | Kind::Keybind | Kind::Button | Kind::Text) {
                return None;
            }
            let value = crate::panel::value(settings, state, id);
            let changed = !same(&value, &crate::panel::value(defaults, state, id));
            Some(Row { id, label, value, changed, section: None })
        })
}

/// What a settings page shows: its title, its groups of options, the open choice's list, the open colour
/// picker and the element being edited.
pub struct PageView<'a> {
    pub title: &'a str,
    pub groups: &'a [Group<'a>],
    pub popup: Option<&'a options::Popup<'a>>,
    pub picker: Option<&'a vantage_ui::picker::Picker<'a>>,
    pub element: &'a str,
    /// Whether any option is a text field, which only the JSON menu can edit.
    pub has_text: bool,
    /// The page's tabs (none for a page that is not split) and the one shown.
    pub tabs: &'a [&'a str],
    pub tab: usize,
}

/// Builds the page for `tab` and hands it to `f`.
pub fn with_page<R>(settings: &Settings, state: &PanelState, tab: usize, f: &mut dyn FnMut(&PageView<'_>) -> R) -> R {
    if tab == WAYPOINTS_PAGE {
        return waypoints_view(settings, state, f);
    }
    if tab == CREDITS_PAGE {
        return credits_view(state, f);
    }
    let defaults = Settings::default();
    let mut all = rows(settings, state, &defaults, tab);
    // The sharing switches belong to the Sharing page alone.
    if tab != 26 {
        all.retain(|row| !row.id.starts_with("share_"));
    }
    // An element's Layout and Style pages list its own options: the shared documents carry other elements' too.
    if matches!(tab, 1 | 2) {
        let element = state.element();
        all.retain(|row| crate::element_options::applies(element, row.id));
        // The shared documents also carry the Glass switch and the element picker, which belong to other pages.
        all.retain(|row| !matches!(row.id, "gp_glass_on" | "element"));
    }
    if tab == 2 {
        // Chroma lives in the colour picker, under the text colour.
        all.retain(|row| !matches!(row.id, "chroma_on" | "chroma_speed" | "chroma_type"));
        // What is particular to the element comes first, in a section of its own.
        let common: Vec<&str> = referenced(2).into_iter().map(|i| CONTROLS[i].1).collect();
        let (mut own, rest): (Vec<Row<'_>>, Vec<Row<'_>>) = all.into_iter().partition(|row| !common.contains(&row.id) && !matches!(row.id, "brackets" | "reverse"));
        for row in &mut own {
            row.section = Some("Options");
        }
        own.extend(rest);
        all = own;
    }
    let titles = section_titles(tab, &all);
    let mut notes = conflict_notes(&all);
    for (note, row) in notes.iter_mut().zip(&all) {
        if note.is_none() {
            *note = crate::element_options::help(row.id).map(str::to_owned);
        }
    }
    let (mut rows, mut kept_titles, mut kept_notes) = (Vec::new(), Vec::new(), Vec::new());
    for ((row, title), note) in all.into_iter().zip(titles).zip(notes) {
        if !switched_off(settings, state, row.id) {
            rows.push(row);
            kept_titles.push(title);
            kept_notes.push(note);
        }
    }
    let (titles, notes) = (kept_titles, kept_notes);
    // A choice opens its list of values on press, so its control is declared under its own id.
    let ids: Vec<String> = rows
        .iter()
        .map(|row| if matches!(row.value, Value::Choice(..)) { format!("choose_{}", row.id) } else { row.id.to_owned() })
        .collect();
    let opts: Vec<Opt<'_>> = rows
        .iter()
        .zip(&ids)
        .zip(&notes)
        .map(|((row, id), note)| Opt {
            id,
            label: row.label,
            help: note.as_deref(),
            kind: match &row.value {
                Value::Toggle(on) => options::Kind::Toggle { on: *on },
                Value::Slider(value, min, max, step) => {
                    options::Kind::Slider { value: *value as f32, min: *min as f32, max: *max as f32, step: *step as f32 }
                }
                Value::Choice(selected, names) => options::Kind::Choice { options: names, selected: (*selected).min(names.len().saturating_sub(1)) },
                Value::Key(key) => options::Kind::Keybind { key },
                Value::Button(label) => options::Kind::Button { label: label.unwrap_or(row.label) },
                Value::Text(value) => options::Kind::Text { value },
            },
            changed: row.changed,
        })
        .collect();
    let element = state.element().label();
    let page = if tab == 7 { "Profiles" } else { TABS.get(tab).copied().unwrap_or("Settings") };
    let title = if matches!(tab, 1 | 2) { format!("{page}: {element}") } else { page.to_owned() };
    // Consecutive rows of one section make a group; a page with no sections is one group named for the page.
    let mut group: Vec<Group<'_>> = Vec::new();
    let mut start = 0;
    for end in 1..=opts.len() {
        if end == opts.len() || titles[end] != titles[start] {
            let heading = if titles[start].is_empty() { title.as_str() } else { titles[start] };
            // The keybind sections are many and long: one is open at a time, and none starts open.
            let keybinds = tab == KEYBINDS_PAGE && rows[start].section.is_some_and(|section| section != APPEARANCE);
            let id = options::group_id(heading);
            let collapsed = if keybinds { !state.open_section(tab, &id) } else { state.section_collapsed(tab, &id, false) };
            group.push(Group { title: heading, collapsed, options: &opts[start..end] });
            start = end;
        }
    }
    if group.is_empty() {
        group.push(Group { title: &title, collapsed: false, options: &opts });
    }
    let matched = options::search(&group, state.option_query());
    let mut shown = options::groups_of(&matched);
    // A split page shows one tab at a time; a search looks through all of them.
    let tabs = tabs_of(tab);
    let tab_names: Vec<&str> = tabs.map_or_else(Vec::new, |tabs| tabs.iter().map(|(name, _)| *name).collect());
    let active_tab = state.page_tab(tab).min(tab_names.len().saturating_sub(1));
    if let Some(tabs) = tabs.filter(|_| state.option_query().is_empty()) {
        shown.retain(|g| tab_of_section(tabs, g.title) == active_tab);
    }
    let element_label = state.element().label();
    let has_text = opts.iter().any(|o| matches!(o.kind, options::Kind::Text { .. }));
    // The open choice's list of values.
    let open = state.open_choice().and_then(|id| match crate::panel::value(settings, state, id) {
        Value::Choice(selected, names) => {
            let label = rows.iter().find(|row| row.id == id).map_or("", |row| row.label);
            Some((label, names, selected.min(names.len().saturating_sub(1))))
        }
        _ => None,
    });
    let popup = open.map(|(label, names, selected)| options::Popup { title: label, options: names, selected });
    let view = state.picker_view();
    let picker = view.map(|(title, hsv, opacity, hex)| {
        let rgb = u32::from_str_radix(hex, 16).unwrap_or(0);
        crate::menu_v2::picker_data(settings, title, hsv, opacity, hex, rgb, picker_chroma(settings, state))
    });
    f(&PageView { title: &title, groups: &shown, popup: popup.as_ref(), picker: picker.as_ref(), element: element_label, has_text, tabs: &tab_names, tab: active_tab })
}

/// One shape of the crosshair preview, in design units inside a box [`PREVIEW_BOX`] across.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PreviewShape {
    /// A bar, as `[x, y, width, height]`, with a corner radius.
    Bar { rect: [f32; 4], radius: f32, color: [f32; 4] },
    /// A ring (or a disc when `inner` is zero) around `centre`.
    Ring { centre: [f32; 2], outer: f32, inner: f32, color: [f32; 4] },
}

/// The side of the crosshair preview's box, in design units.
pub const PREVIEW_BOX: f32 = 112.0;

/// The crosshair at rest as shapes, back to front, from the settings.
#[must_use]
pub fn crosshair_shapes(settings: &Settings) -> Vec<PreviewShape> {
    use crate::crosshair::{self, Target};
    let c = &settings.crosshair;
    let frame = c.frame(Target::None, false);
    let look = c.look(false, false);
    let outline = if c.outline && frame.outline[3] > 0.0 { crosshair::snap(c.outline_width as f32, 1) } else { 0.0 };
    let half = PREVIEW_BOX / 2.0;
    let p = crosshair::preview_with(&look, outline, c.outline_round, half);
    let ring = |r: Option<crosshair::Ring>, centre: [f32; 2], color: [f32; 4]| {
        r.map(|r| PreviewShape::Ring { centre, outer: r.radius + r.width / 2.0, inner: (r.radius - r.width / 2.0).max(0.0), color })
    };
    let middle = [half, half];
    let mut out: Vec<PreviewShape> = Vec::new();
    out.extend(ring(p.ring_edge, middle, frame.outline));
    out.extend(ring(p.disc_edge, p.disc_at, frame.outline));
    out.extend(p.edges.iter().zip(&p.edge_radius).map(|(rect, radius)| PreviewShape::Bar { rect: *rect, radius: *radius, color: frame.outline }));
    out.extend(ring(p.ring, middle, frame.fill));
    out.extend(ring(p.disc, p.disc_at, frame.fill));
    out.extend(p.fill.iter().zip(&p.fill_radius).map(|(rect, radius)| PreviewShape::Bar { rect: *rect, radius: *radius, color: frame.fill }));
    out
}

/// The picker card for the colour being edited.
/// The chroma a colour picker offers: for the text colour of an element, whose chroma it is.
fn picker_chroma(settings: &Settings, state: &PanelState) -> Option<vantage_ui::picker::Chroma> {
    let target = state.picker_target()?;
    if !(target == "text_color" || target.ends_with("_text_color")) {
        return None;
    }
    let on = matches!(crate::panel::value(settings, state, "chroma_on"), Value::Toggle(true));
    let Value::Slider(speed, min, max, step) = crate::panel::value(settings, state, "chroma_speed") else { return None };
    Some(vantage_ui::picker::Chroma { on, speed: speed as f32, min: min as f32, max: max as f32, step: step as f32 })
}

fn picker_data<'a>(settings: &'a Settings, title: &'a str, hsv: [f32; 3], opacity: Option<u32>, hex: &'a str, rgb: u32, chroma: Option<vantage_ui::picker::Chroma>) -> vantage_ui::picker::Picker<'a> {
    vantage_ui::picker::Picker {
        title,
        hsv,
        opacity,
        hex,
        saved: settings.gameplay.favorite_colors.contains(&rgb),
        recent: &settings.gameplay.recent_colors,
        favorites: &settings.gameplay.favorite_colors,
        presets: &crate::menu::PRESETS,
        to_rgb: crate::menu::hsv_rgb,
        chroma,
    }
}

/// The blur and dimming of the world behind the menu.
fn backdrop(settings: &Settings) -> Backdrop {
    Backdrop {
        blur: settings.gameplay.menu_blur() as f32,
        brightness: settings.gameplay.menu_backdrop().0 as f32,
        saturation: settings.gameplay.menu_backdrop().1 as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_option_is_disabled_while_the_switch_it_depends_on_is_off() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        for (child, parent) in DEPENDS_ON {
            assert!(!matches!(crate::panel::value(&settings, &state, parent), Value::Key(_) | Value::Text(_)), "{parent} is a switch");
            assert!(!matches!(crate::panel::value(&settings, &state, child), Value::Button(_)), "{child} is an option");
        }
        let off = (settings.reach_highlight, display(&settings, &state, "reach_highlight_color"));
        assert_eq!(off.1 == Display::Disabled, !off.0);
        let flip = if settings.reach_highlight { 0.0 } else { 1.0 };
        state.event(&mut settings, "reach_highlight", flip);
        assert_eq!(display(&settings, &state, "reach_highlight_color") == Display::Disabled, !settings.reach_highlight);
        assert_eq!(display(&settings, &state, "choose_reach_highlight_color") == Display::Disabled, !settings.reach_highlight);
        assert_eq!(display(&settings, &state, "hud_fps"), Display::Shown);
    }

    #[test]
    fn preferences_list_the_menus_own_switches_and_keybinds_do_not() {
        let settings = Settings::default();
        let state = PanelState::default();
        let ids = |page: usize| with_virtual(&settings, &state, page, &mut |view| view.groups.iter().flat_map(|g| g.options.iter().map(|o| o.id.to_owned())).collect::<Vec<_>>());
        let (prefs, keys) = (ids(PREFERENCES), ids(KEYBINDS));
        for (id, _, _) in crate::menu_prefs::PREFS {
            assert!(prefs.iter().any(|p| p == id), "{id} is on Preferences");
            assert!(!keys.iter().any(|p| p == id), "{id} is not on Keybinds");
        }
    }

    #[test]
    fn each_element_lists_only_its_own_options() {
        let mut settings = Settings::default();
        let ids = |settings: &mut Settings, element: usize, tab: usize| {
            let mut state = PanelState::default();
            state.event(settings, &format!("opt_{element}"), 1.0);
            state.event(settings, &format!("tab_{tab}"), 1.0);
            with_page(settings, &state, tab, &mut |v| v.groups.iter().flat_map(|g| g.options.iter().map(|o| o.id.to_owned())).collect::<Vec<_>>())
        };
        let (cps, fps) = (ids(&mut settings, 1, 2), ids(&mut settings, 2, 2));
        assert!(cps.iter().any(|id| id == "choose_cps_mode") && !fps.iter().any(|id| id == "choose_cps_mode"), "only CPS has its mode");
        assert!(fps.iter().any(|id| id == "labels"), "FPS keeps the common style options");
        // Layout: Armor's rows are Armor's alone.
        let (armor, fps_layout) = (ids(&mut settings, 8, 1), ids(&mut settings, 2, 1));
        assert!(armor.iter().any(|id| id == "armor_gap") && !fps_layout.iter().any(|id| id.contains("armor")));
        assert!(!fps_layout.iter().any(|id| id == "show_chunk"));
        // An element's own options come first in a section of their own.
        let coords = with_page(&settings, &{ let mut st = PanelState::default(); st.event(&mut settings.clone(), "opt_3", 1.0); st.event(&mut settings.clone(), "tab_2", 1.0); st }, 2, &mut |v| v.groups.first().map(|g| g.title.to_owned()));
        assert_eq!(coords.as_deref(), Some("Options"));
    }

    #[test]
    fn the_effects_page_lists_every_option_in_sections_and_follows_its_switches() {
        let mut settings = Settings::default();
        let state = PanelState::default();
        let ids = |settings: &Settings| with_virtual(settings, &state, EFFECTS, &mut |view| view.groups.iter().flat_map(|g| g.options.iter().map(|o| o.id.to_owned())).collect::<Vec<_>>());
        let shown = ids(&settings);
        for control in crate::effects::CONTROLS {
            assert!(shown.iter().any(|id| id == control.id || *id == format!("choose_{}", control.id)), "{} is on the page", control.id);
        }
        let titles = with_virtual(&settings, &state, EFFECTS, &mut |view| view.groups.iter().map(|g| g.title.to_owned()).collect::<Vec<_>>());
        assert_eq!(titles, ["Fog", "Damage tint", "Motion blur", "Vignette", "Colour grading", "Custom sky", "Better Sounds", "Nick hider", "Tab list"]);
        assert_eq!(display(&settings, &state, "fx_fog_start"), Display::Disabled, "the fog's options wait for its switch");
        settings.effects.fog_on = true;
        assert_eq!(display(&settings, &state, "fx_fog_start"), Display::Shown);
        // A slider moved in the menu reaches the settings, and a reset restores the default.
        let mut panel = PanelState::default();
        panel.event(&mut settings, "fx_fog_end", 200.0);
        assert_eq!(settings.effects.fog_end, 200.0);
        panel.event(&mut settings, "fx_fog_end_reset", 1.0);
        assert_eq!(settings.effects.fog_end, crate::effects::EffectSettings::default().fog_end);
    }

    #[test]
    fn every_keybind_is_on_the_keybinds_page_in_a_named_section() {
        let settings = Settings::default();
        let state = PanelState::default();
        let (groups, ids) = with_virtual(&settings, &state, KEYBINDS, &mut |view| {
            (view.groups.iter().map(|g| (g.title.to_owned(), g.options.len())).collect::<Vec<_>>(), view.groups.iter().flat_map(|g| g.options.iter().map(|o| o.id.trim_start_matches("choose_").to_owned())).collect::<Vec<_>>())
        });
        for (id, _) in CONTROLS.iter().filter(|(kind, id, _)| *kind == Kind::Keybind && !is_furniture(KEYBINDS_PAGE, id)).map(|(_, id, label)| (id, label)) {
            assert!(ids.iter().any(|shown| shown == id), "{id} is on the page");
        }
        for (title, count) in &groups {
            assert!(!title.starts_with("Other keys") && *title != "More keys", "{title} ({count}) is a section with no name of its own: {:?}", CONTROLS.iter().filter(|(k, id, _)| *k == Kind::Keybind && key_category(id) == "More keys" && !option_owners(&state).contains_key(id)).map(|c| c.1).collect::<Vec<_>>());
        }
        // The named sections hold their keys.
        assert_eq!(key_category("key_hud_fps"), "HUD elements");
        assert_eq!(key_category("key_wp_add"), "Waypoints and markers");
        assert_eq!(key_category("key_persp_free"), "Camera");
        assert_eq!(key_category("key_hive_rq"), "Chat and servers");
        // Every key that no page owns has a category of its own.
        let owners = option_owners(&state);
        for (_, id, _) in CONTROLS.iter().filter(|(kind, id, _)| *kind == Kind::Keybind && !is_furniture(KEYBINDS_PAGE, id)) {
            if !owners.contains_key(id) {
                assert!(key_category(id) != "More keys" || false, "{id} has no section");
            }
        }
    }

    #[test]
    fn a_scene_page_keeps_escape_from_closing_the_menu_while_a_key_is_bound() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        let flag = |settings: &Settings, state: &PanelState| serde_json::from_str::<serde_json::Value>(&scene_panel(settings, state, 0)).unwrap()["capture_key"].as_bool();
        assert_eq!(flag(&settings, &state), Some(false));
        state.event(&mut settings, "menu_key", 1.0);
        assert_eq!(flag(&settings, &state), Some(true));
        state.capture(&mut settings, &["Escape".into()]);
        assert_eq!(flag(&settings, &state), Some(false));
    }

    #[test]
    fn every_mod_has_a_card_with_a_display_name_and_a_known_category() {
        let settings = Settings::default();
        let state = PanelState::default();
        let cards = cards(&settings, &state);
        // The mods, then a card for each screen effect.
        assert_eq!(cards.len(), MODS.len() + EFFECT_CARDS.len());
        assert!(cards[MODS.len()..].iter().zip(EFFECT_CARDS).zip(EFFECT_OPEN).all(|((card, (id, name)), open)| card.id == id && card.name == name && card.open == open));
        for card in &cards {
            assert!(!card.name.is_empty(), "{} has no name", card.id);
            assert!(CATEGORIES.contains(&card.category));
        }
    }

    #[test]
    fn every_effect_card_opens_a_page_with_its_own_section_alone() {
        let settings = Settings::default();
        let state = PanelState::default();
        for (n, (_, name)) in EFFECT_CARDS.iter().enumerate() {
            let titles = with_virtual(&settings, &state, EFFECT_PAGE + n, &mut |view| view.groups.iter().map(|g| g.title.to_owned()).collect::<Vec<_>>());
            assert_eq!(titles, [*name, "Defaults"], "the page of {name}, and its reset");
        }
    }

    #[test]
    fn the_fog_is_set_under_the_weather_changer_and_has_no_card_of_its_own() {
        let settings = Settings::default();
        let state = PanelState::default();
        let ids = with_page(&settings, &state, WEATHER_PAGE, &mut |v| v.groups.iter().flat_map(|g| g.options.iter().map(|o| o.id.to_owned())).collect::<Vec<_>>());
        for id in ["fx_fog_on", "fx_fog_start", "fx_fog_end", "fx_fog_strength", "choose_fx_fog_color"] {
            assert!(ids.iter().any(|shown| shown == id), "{id} is on the Weather changer's page");
        }
        assert!(!cards(&settings, &state).iter().any(|card| card.id.starts_with("fx_fog")));
        // Each effect's own page lists its section alone.
        let sections = |n: usize| with_virtual(&settings, &state, EFFECT_PAGE + n, &mut |v| v.groups.iter().map(|g| g.title.to_owned()).collect::<Vec<_>>());
        assert_eq!(sections(0), ["Damage tint", "Defaults"]);
        assert_eq!(sections(1), ["Motion blur", "Defaults"]);
    }

    #[test]
    fn the_option_search_finds_options_of_every_mod_and_offers_itself_while_typing() {
        let settings = Settings::default();
        let mut state = PanelState::default();
        let hits = search_options(&settings, &state, "smoothness");
        assert!(hits.iter().any(|hit| hit.tab == 4 && hit.id == "zoom_smooth" && hit.page == "Zoom"), "{hits:?}");
        let fog = search_options(&settings, &state, "thickness");
        assert!(fog.iter().any(|hit| hit.id == "fx_fog_strength"), "the fog under the Weather changer is searched too");
        assert!(search_options(&settings, &state, "   ").is_empty());
        // The page lists the matches, a section for each page, each with a button that opens the option.
        let (ids, titles) = {
            let mut first = PanelState::default();
            first.field(&mut Settings::default(), "module_search", "smoothness", true);
            with_virtual(&settings, &first, SEARCH, &mut |view| (view.groups.iter().flat_map(|g| g.options.iter().map(|o| o.id.to_owned())).collect::<Vec<_>>(), view.groups.iter().map(|g| g.title.to_owned()).collect::<Vec<_>>()))
        };
        assert!(ids.iter().any(|id| id == "jump_4:zoom_smooth"), "{ids:?}");
        assert!(titles.iter().any(|title| title == "Zoom"));
        // The chip that opens it shows only once something is typed.
        assert!(!grid(&settings, &state).2.iter().any(|(_, number)| *number == SEARCH_CHIP));
        state.field(&mut Settings::default(), "module_search", "smooth", true);
        assert!(grid(&settings, &state).2.iter().any(|(_, number)| *number == SEARCH_CHIP));
    }

    #[test]
    fn a_favourite_in_the_settings_is_a_favourite_on_its_card() {
        let mut settings = Settings::default();
        let state = PanelState::default();
        let id = MODS[3].0;
        settings.favorites.push(id.to_owned());
        let cards = cards(&settings, &state);
        assert!(cards[3].favorite);
        assert_eq!(cards.iter().filter(|c| c.favorite).count(), 1);
    }

    #[test]
    fn every_chip_presses_the_filter_the_old_menu_names_and_every_open_button_has_an_id() {
        for number in 0..6 {
            assert_eq!(chip_number(filter_of(number)), number);
        }
        let open = open_ids();
        assert_eq!(open.len(), MODS.len());
        assert!(open.iter().all(|id| !id.is_empty()), "a card has no open control");
    }

    #[test]
    fn a_choice_is_picked_from_its_list_and_reset_restores_the_default() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        state.event(&mut settings, "tab_16", 1.0);
        // Menu blur: change a slider, then reset it.
        let before = settings.gameplay.blur_amount;
        state.event(&mut settings, "gp_blur", before as f32 + 3.0);
        assert_ne!(settings.gameplay.blur_amount, before);
        state.event(&mut settings, "gp_blur_reset", 0.0);
        assert_eq!(settings.gameplay.blur_amount, before);
        // Time changer: its choice steps by its own cycle id.
        state.event(&mut settings, "tab_11", 1.0);
        let (at, count) = match crate::panel::value(&settings, &state, "gp_time") {
            Value::Choice(at, names) => (at, names.len()),
            _ => panic!("gp_time is a choice"),
        };
        state.event(&mut settings, "choose_gp_time", 1.0);
        assert_eq!(state.open_choice(), Some("gp_time"));
        let pick = (at + 1) % count;
        state.event(&mut settings, &format!("pick_{pick}"), 1.0);
        let Value::Choice(next, _) = crate::panel::value(&settings, &state, "gp_time") else { panic!() };
        assert_eq!(next, pick);
        assert_eq!(state.open_choice(), None, "picking closes the list");
    }

    #[test]
    fn page_furniture_is_never_listed_as_an_option() {
        let settings = Settings::default();
        let state = PanelState::default();
        let defaults = Settings::default();
        for &tab in &CONVERTED {
            for row in rows(&settings, &state, &defaults, tab) {
                assert!(!is_furniture(tab, row.id), "{} is furniture", row.id);
            }
        }
    }

    #[test]
    fn every_credit_line_fits_its_row() {
        for (title, lines) in CREDITS {
            for line in lines {
                assert!(line.chars().count() <= CREDIT_LINE, "{title}: {line:?} is too long");
            }
        }
    }

    #[test]
    fn dependent_options_and_section_starts_name_real_options_and_switches() {
        let settings = Settings::default();
        let state = PanelState::default();
        for (option, switch) in DEPENDS {
            let control = |id: &str| CONTROLS.iter().find(|c| c.1 == id);
            assert!(control(option).is_some(), "{option} is not a control");
            assert!(matches!(control(switch), Some((Kind::Toggle, ..))), "{switch} is not a switch");
            assert!(matches!(crate::panel::value(&settings, &state, switch), Value::Toggle(_)));
        }
        for (tab, starts) in SECTIONS {
            let listed: Vec<&str> = rows_of(&settings, &state, &Settings::default(), tab).map(|row| row.id).collect();
            for (id, _) in starts {
                assert!(listed.contains(id) || is_zoom_extra(id), "{id} is not an option of page {tab}");
            }
        }
    }

    #[test]
    fn an_option_hides_while_its_switch_is_off_and_returns_when_it_is_on() {
        let mut settings = Settings::default();
        settings.crosshair.dot = false;
        let state = PanelState::default();
        assert!(switched_off(&settings, &state, "ch_dot_round"));
        settings.crosshair.dot = true;
        assert!(!switched_off(&settings, &state, "ch_dot_round"));
        assert!(!switched_off(&settings, &state, "ch_dot"));
    }

    #[test]
    fn the_custom_row_opens_the_picker_and_its_sliders_set_the_colour_that_apply_keeps() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        state.event(&mut settings, "choose_hit_color", 1.0);
        state.event(&mut settings, &format!("pick_{}", crate::config::CUSTOM_ROW), 1.0);
        assert!(state.picker_view().is_some(), "the Custom row opens the picker");
        // Full saturation and brightness at hue 0 is pure red.
        state.event(&mut settings, "pk_hue", 0.0);
        state.event(&mut settings, "pk_x", 1.0);
        state.event(&mut settings, "pk_y", 0.0);
        assert_eq!(state.picker_view().unwrap().3, "FF0000");
        state.event(&mut settings, "pk_op", 40.0);
        assert_eq!(state.picker_view().unwrap().2, Some(40));
        let before = settings.clone();
        state.event(&mut settings, "ed_ok", 1.0);
        assert!(state.picker_view().is_none(), "Apply closes the picker");
        assert_ne!(settings.hit_color, before.hit_color);
        assert_eq!(crate::config::color_rgb(settings.hit_color), 0xFF0000);
    }

    #[test]
    fn keybinds_on_the_same_key_name_each_other_and_unbound_ones_never_conflict() {
        let row = |id: &'static str, label: &'static str, key: &'static str| Row { id, label, value: Value::Key(key), changed: false, section: None };
        let rows = [row("a", "Alpha", "KeyZ"), row("b", "Beta", "KeyZ"), row("c", "Gamma", "KeyX"), row("d", "Delta", ""), row("e", "Eps", "")];
        let notes = conflict_notes(&rows);
        assert_eq!(notes[0].as_deref(), Some("Also used by Beta"));
        assert_eq!(notes[1].as_deref(), Some("Also used by Alpha"));
        assert_eq!((notes[2].as_ref(), notes[3].as_ref(), notes[4].as_ref()), (None, None, None));
    }

    #[test]
    fn the_general_page_lists_every_keybind_once_in_its_own_section() {
        let settings = Settings::default();
        let state = PanelState::default();
        let defaults = Settings::default();
        let all = rows(&settings, &state, &defaults, KEYBINDS_PAGE);
        let keys: Vec<&str> = all.iter().filter(|r| matches!(r.value, Value::Key(_))).map(|r| r.id).collect();
        for id in &keys {
            assert_eq!(keys.iter().filter(|k| *k == id).count(), 1, "{id} is listed twice");
        }
        let expected = CONTROLS.iter().filter(|(kind, ..)| *kind == Kind::Keybind).count();
        assert_eq!(keys.len(), expected);
    }

    #[test]
    fn the_editor_panel_keeps_the_gameplay_hud_on_the_screen_under_its_chrome() {
        let panel: serde_json::Value = serde_json::from_str(&editor_panel()).unwrap();
        assert_eq!(panel["show_gameplay_hud"], serde_json::Value::Bool(true));
        assert!(panel["controls"].as_array().is_some_and(Vec::is_empty), "nothing takes a press but the toolkit");
    }

    #[test]
    fn a_split_page_shows_one_tab_at_a_time_and_a_search_looks_through_all() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        state.event(&mut settings, &format!("tab_{ZOOM_PAGE}"), 1.0);
        let ids = |state: &PanelState| with_page(&Settings::default(), state, ZOOM_PAGE, &mut |v| (v.tab, v.tabs.len(), v.groups.iter().flat_map(|g| g.options.iter().map(|o| o.id.to_owned())).collect::<Vec<_>>()));
        let (tab, count, first) = ids(&state);
        assert_eq!((tab, count), (0, 4));
        assert!(first.contains(&"zoom_initial".to_owned()) && !first.contains(&"zoom_sec_amount".to_owned()));
        state.event(&mut settings, "ptab_2", 1.0);
        let (tab, _, second) = ids(&state);
        assert_eq!(tab, 2);
        assert!(second.contains(&"zoom_sec_amount".to_owned()) && !second.contains(&"zoom_initial".to_owned()));
    }

    #[test]
    fn the_zoom_page_lists_the_secondary_zoom_and_the_wheel_and_each_edits_its_setting() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        let ids: Vec<&str> = rows(&settings, &state, &Settings::default(), ZOOM_PAGE).iter().map(|row| row.id).collect();
        for (id, ..) in ZOOM_EXTRA {
            assert!(ids.contains(&id), "{id} is not listed on the Zoom page");
        }
        let at = |id: &str| ids.iter().position(|i| *i == id).unwrap();
        assert!(at("zoom_scroll") < at("zoom_steps") && at("zoom_sec_hud") < at("zoom_p_default"));
        state.event(&mut settings, "zoom_scroll", 0.0);
        state.event(&mut settings, "zoom_sec_amount", 7.0);
        state.event(&mut settings, "zoom_sec_in", 2.0);
        state.event(&mut settings, "zoom_sec_out", 3.0);
        state.event(&mut settings, "zoom_sec_hud", 0.0);
        let z = &settings.zoom;
        assert_eq!((z.scroll_zoom, z.secondary_zoom, z.secondary_in_time, z.secondary_out_time, z.secondary_hide_hud), (false, 7.0, 2.0, 3.0, false));
        state.event(&mut settings, "zoom_hand", 0.0);
        state.event(&mut settings, "zoom_bob", 1.0);
        state.event(&mut settings, "zoom_cine", 40.0);
        state.event(&mut settings, "zoom_spy_zoom", 2.0);
        state.event(&mut settings, "zoom_spy_overlay", 1.0);
        let feel = &settings.zoom.feel;
        assert_eq!((feel.affect_hand_fov, feel.relative_view_bobbing, feel.cinematic_camera), (false, true, 40.0));
        assert_eq!((feel.spyglass_zoom.index(), feel.spyglass_overlay.index()), (2, 1));
        state.event(&mut settings, "zoom_sec_amount_reset", 1.0);
        assert_eq!(settings.zoom.secondary_zoom, Settings::default().zoom.secondary_zoom);
    }
}
