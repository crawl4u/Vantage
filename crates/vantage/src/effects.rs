//! Screen effects drawn by post passes: a fog of your own colour and distance, a tint when you are hurt and a blur that
//! follows how fast the view turns. Each is a pass the host runs after the scene; this module holds the settings, the
//! shaders and the small state that turns the game's facts into the passes' parameters.

use serde::{Deserialize, Serialize};

use crate::menu::Value;

/// The colours an effect can take, by name.
pub const COLOUR_NAMES: [&str; 8] = ["Sky", "White", "Grey", "Black", "Red", "Orange", "Green", "Purple"];
/// The colour at `index` of [`COLOUR_NAMES`], as red, green and blue from 0 to 1.
#[must_use]
pub fn colour_rgb(index: usize) -> [f32; 3] {
    COLOURS[index.min(COLOURS.len() - 1)]
}

/// How a ping reads in the Tab List: just the number, or with its unit.
pub const TAB_PING_STYLES: [&str; 2] = ["Number", "Number and ms"];

/// How the Tab List opens: while its key is held, or flipped on each press.
pub const TAB_MODES: [&str; 2] = ["Held", "Toggle"];
const COLOURS: [[f32; 3]; 8] = [[0.55, 0.70, 0.92], [1.0, 1.0, 1.0], [0.55, 0.55, 0.58], [0.0, 0.0, 0.0], [0.85, 0.12, 0.10], [0.95, 0.5, 0.1], [0.2, 0.7, 0.3], [0.55, 0.25, 0.85]];

/// How an option is edited.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Toggle,
    Slider { min: f64, max: f64, step: f64 },
    Choice,
}

/// One option of the Effects page: its control id, name, line of help, section and editor.
#[derive(Clone, Copy, Debug)]
pub struct Control {
    pub id: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub section: &'static str,
    pub kind: Kind,
}

const fn slider(min: f64, max: f64, step: f64) -> Kind {
    Kind::Slider { min, max, step }
}

/// Every option, in page order.
pub const CONTROLS: [Control; 56] = [
    Control { id: "fx_fog_on", label: "Fog", help: "Fades the distance into a colour of your choice.", section: "Fog", kind: Kind::Toggle },
    Control { id: "fx_fog_start", label: "Starts at", help: "Blocks from you where the fog begins.", section: "Fog", kind: slider(0.0, 200.0, 2.0) },
    Control { id: "fx_fog_end", label: "Full at", help: "Blocks from you where the fog is as thick as it gets.", section: "Fog", kind: slider(8.0, 400.0, 4.0) },
    Control { id: "fx_fog_strength", label: "Thickness (%)", help: "How much of the colour the thickest fog shows.", section: "Fog", kind: slider(0.0, 100.0, 5.0) },
    Control { id: "fx_fog_color", label: "Colour", help: "", section: "Fog", kind: Kind::Choice },
    Control { id: "fx_tint_on", label: "Damage tint", help: "Flashes the edges of the screen when you are hurt.", section: "Damage tint", kind: Kind::Toggle },
    Control { id: "fx_tint_strength", label: "Strength (%)", help: "", section: "Damage tint", kind: slider(10.0, 100.0, 5.0) },
    Control { id: "fx_tint_color", label: "Colour", help: "", section: "Damage tint", kind: Kind::Choice },
    Control { id: "fx_blur_on", label: "Motion blur", help: "Blends each frame with the one before it, hand and held item included.", section: "Motion blur", kind: Kind::Toggle },
    Control { id: "fx_blur_strength", label: "Strength (%)", help: "", section: "Motion blur", kind: slider(10.0, 100.0, 5.0) },
    Control { id: "fx_vig_on", label: "Vignette", help: "Darkens, or tints, the corners of the screen.", section: "Vignette", kind: Kind::Toggle },
    Control { id: "fx_vig_strength", label: "Strength (%)", help: "How much of the colour the corners show.", section: "Vignette", kind: slider(0.0, 100.0, 5.0) },
    Control { id: "fx_vig_size", label: "Clear centre (%)", help: "How much of the screen stays untouched.", section: "Vignette", kind: slider(10.0, 95.0, 5.0) },
    Control { id: "fx_vig_color", label: "Colour", help: "", section: "Vignette", kind: Kind::Choice },
    Control { id: "fx_grade_on", label: "Colour grading", help: "Changes how vivid, contrasty and bright the picture is.", section: "Colour grading", kind: Kind::Toggle },
    Control { id: "fx_grade_sat", label: "Saturation (%)", help: "", section: "Colour grading", kind: slider(0.0, 200.0, 5.0) },
    Control { id: "fx_grade_contrast", label: "Contrast (%)", help: "", section: "Colour grading", kind: slider(50.0, 150.0, 5.0) },
    Control { id: "fx_grade_bright", label: "Brightness (%)", help: "", section: "Colour grading", kind: slider(50.0, 150.0, 5.0) },
    Control { id: "fx_sky_on", label: "Custom sky", help: "Paints the sky in colours of your own where nothing is in front of it.", section: "Custom sky", kind: Kind::Toggle },
    Control { id: "fx_sky_strength", label: "Strength (%)", help: "How much of the game's own sky is replaced.", section: "Custom sky", kind: slider(0.0, 100.0, 5.0) },
    Control { id: "fx_sky_top", label: "Top colour", help: "", section: "Custom sky", kind: Kind::Choice },
    Control { id: "fx_sky_bottom", label: "Horizon colour", help: "", section: "Custom sky", kind: Kind::Choice },
    Control { id: "fx_snd_on", label: "Better Sounds", help: "Silences the kinds of sound you pick below.", section: "Better Sounds", kind: Kind::Toggle },
    Control { id: "fx_snd_steps", label: "Footsteps", help: "Mutes the sound of anyone walking.", section: "Better Sounds", kind: Kind::Toggle },
    Control { id: "fx_snd_weather", label: "Rain and thunder", help: "Mutes the sound of the weather.", section: "Better Sounds", kind: Kind::Toggle },
    Control { id: "fx_snd_mobs", label: "Mob idle sounds", help: "Mutes the grunts and groans mobs make while idle.", section: "Better Sounds", kind: Kind::Toggle },
    Control { id: "fx_snd_hurt", label: "Your hurt sound", help: "Mutes the sound you make when you take damage.", section: "Better Sounds", kind: Kind::Toggle },
    Control { id: "fx_snd_cave", label: "Cave ambience", help: "Mutes the eerie sounds underground.", section: "Better Sounds", kind: Kind::Toggle },
    Control { id: "fx_nick_on", label: "Nick hider", help: "Hides the names floating over players.", section: "Nick hider", kind: Kind::Toggle },
    Control { id: "fx_nick_self", label: "Hide my own name", help: "Hides your own nametag, even where the game would show it.", section: "Nick hider", kind: Kind::Toggle },
    Control { id: "fx_nick_others", label: "Hide other players' names", help: "Hides every other player's nametag.", section: "Nick hider", kind: Kind::Toggle },
    Control { id: "fx_tab_on", label: "Tab list", help: "Draws the player list itself, in place of the game's.", section: "Tab list", kind: Kind::Toggle },
    Control { id: "fx_tab_mode", label: "Mode", help: "Held shows the list while its key is down; Toggle flips it open and shut on each press.", section: "Tab list", kind: Kind::Choice },
    Control { id: "fx_tab_limit", label: "Player limit", help: "How many players the list shows.", section: "Tab list", kind: slider(4.0, 80.0, 1.0) },
    Control { id: "fx_tab_anim", label: "Animation", help: "Slides the list open and shut instead of snapping.", section: "Tab list", kind: Kind::Toggle },
    Control { id: "fx_tab_anim_ms", label: "Animation time (ms)", help: "How long the slide takes.", section: "Tab list", kind: slider(0.0, 1000.0, 25.0) },
    Control { id: "fx_tab_shadow", label: "Text shadow", help: "Draws a shadow behind the names.", section: "Tab list", kind: Kind::Toggle },
    Control { id: "fx_tab_self_top", label: "Show me at the top", help: "Puts your own name first in the list.", section: "Tab list", kind: Kind::Toggle },
    Control { id: "fx_tab_head", label: "Show player's head", help: "Draws each player's face before their name.", section: "Tab list", kind: Kind::Toggle },
    Control { id: "fx_tab_hat", label: "Hat layer", help: "Draws the hat layer of the skin over each face.", section: "Tab list", kind: Kind::Toggle },
    Control { id: "fx_tab_ping", label: "Show my ping", help: "Shows your own ping after your name. The game gives no one else's.", section: "Tab list", kind: Kind::Toggle },
    Control { id: "fx_tab_health", label: "Show health", help: "Adds each nearby player's health.", section: "Tab list", kind: Kind::Toggle },
    Control { id: "fx_tab_distance", label: "Show distance", help: "Adds how many blocks away each nearby player is.", section: "Tab list", kind: Kind::Toggle },
    Control { id: "fx_tab_widget_opacity", label: "Row opacity (%)", help: "How solid the strip behind each name is.", section: "Tab list", kind: slider(0.0, 100.0, 0.5) },
    Control { id: "fx_tab_widget_color", label: "Row colour", help: "", section: "Tab list", kind: Kind::Choice },
    Control { id: "fx_tab_body_on", label: "Main background", help: "Draws a box behind the whole list. Off, like the game's own list.", section: "Tab list", kind: Kind::Toggle },
    Control { id: "fx_tab_rounded", label: "Rounded corners", help: "Rounds the corners of the strips and the box. Off, they are square like the game's own list.", section: "Tab list", kind: Kind::Toggle },
    Control { id: "fx_tab_body_opacity", label: "Background opacity (%)", help: "How solid the main background is, once it is on.", section: "Tab list", kind: slider(0.0, 100.0, 1.0) },
    Control { id: "fx_tab_body_color", label: "Background colour", help: "", section: "Tab list", kind: Kind::Choice },
    Control { id: "fx_tab_name_color", label: "Name colour", help: "The colour of names the server does not colour itself.", section: "Tab list", kind: Kind::Choice },
    Control { id: "fx_tab_ping_style", label: "Ping text", help: "Whether a ping shows just its number or its unit too.", section: "Tab list", kind: Kind::Choice },
    Control { id: "fx_tab_row_round", label: "Row corner radius", help: "How round the strips are, once rounded corners are on.", section: "Tab list", kind: slider(0.0, 4.0, 0.5) },
    Control { id: "fx_tab_body_round", label: "Background corner radius", help: "How round the main background is, once rounded corners are on.", section: "Tab list", kind: slider(0.0, 8.0, 0.5) },
    Control { id: "fx_tab_row_height", label: "Row height", help: "How tall each row is, in pixels. Nine fits the text exactly.", section: "Tab list", kind: slider(8.0, 16.0, 1.0) },
    Control { id: "fx_tab_row_gap", label: "Row spacing", help: "Pixels between one row and the next.", section: "Tab list", kind: slider(0.0, 4.0, 1.0) },
    Control { id: "fx_tab_col_gap", label: "Column spacing", help: "Pixels between one column and the next.", section: "Tab list", kind: slider(0.0, 16.0, 1.0) },
];

/// The screen effects' settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectSettings {
    pub fog_on: bool,
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_strength: f32,
    pub fog_colour: usize,
    pub tint_on: bool,
    pub tint_strength: f32,
    pub tint_colour: usize,
    pub blur_on: bool,
    pub blur_strength: f32,
    pub vig_on: bool,
    pub vig_strength: f32,
    pub vig_size: f32,
    pub vig_colour: usize,
    pub grade_on: bool,
    pub grade_sat: f32,
    pub grade_contrast: f32,
    pub grade_bright: f32,
    pub sky_on: bool,
    pub sky_strength: f32,
    pub sky_top: usize,
    pub sky_bottom: usize,
    pub snd_on: bool,
    /// Which kinds of sound Better Sounds silences: footsteps, weather, mobs, your hurt sound, caves.
    pub snd_kinds: [bool; 5],
    pub nick_on: bool,
    pub nick_self: bool,
    pub nick_others: bool,
    pub tab_on: bool,
    pub tab_health: bool,
    pub tab_distance: bool,
    /// Index into [`TAB_MODES`].
    pub tab_mode: usize,
    /// How many players the Tab List shows, 4 to 80.
    pub tab_limit: f32,
    pub tab_anim: bool,
    /// Milliseconds the open and shut slide takes.
    pub tab_anim_ms: f32,
    pub tab_shadow: bool,
    pub tab_self_top: bool,
    pub tab_ping: bool,
    /// Whether each row shows the player's face, and the skin's hat layer over it.
    pub tab_head: bool,
    pub tab_hat: bool,
    pub tab_widget_opacity: f32,
    pub tab_widget_colour: usize,
    pub tab_body_opacity: f32,
    pub tab_body_colour: usize,
    /// Whether the box behind the whole list is drawn.
    pub tab_body_on: bool,
    /// Whether the strips and the box have round corners.
    pub tab_rounded: bool,
    /// The colour of names the server leaves uncoloured.
    pub tab_name_colour: usize,
    /// Index into [`TAB_PING_STYLES`].
    pub tab_ping_style: usize,
    /// Corner radius of each row's strip and of the box behind the list, in GUI pixels; 0 is square.
    pub tab_row_round: f32,
    pub tab_body_round: f32,
    /// Pixels between rows and between columns.
    pub tab_row_gap: f32,
    /// How tall each row is, in GUI pixels.
    pub tab_row_height: f32,
    pub tab_col_gap: f32,
}

impl Default for EffectSettings {
    fn default() -> Self {
        Self { fog_on: false, fog_start: 24.0, fog_end: 96.0, fog_strength: 60.0, fog_colour: 0, tint_on: false, tint_strength: 60.0, tint_colour: 4, blur_on: false, blur_strength: 50.0, vig_on: false, vig_strength: 50.0, vig_size: 55.0, vig_colour: 3, grade_on: false, grade_sat: 115.0, grade_contrast: 105.0, grade_bright: 100.0, sky_on: false, sky_strength: 100.0, sky_top: 7, sky_bottom: 5, snd_on: false, snd_kinds: [false; 5], nick_on: false, nick_self: true, nick_others: false, tab_on: false, tab_health: true, tab_distance: true, tab_mode: 0, tab_limit: 80.0, tab_anim: true, tab_anim_ms: 400.0, tab_shadow: true, tab_self_top: false, tab_ping: true, tab_head: true, tab_hat: true, tab_widget_opacity: 12.5, tab_widget_colour: 1, tab_body_opacity: 0.0, tab_body_colour: 3, tab_body_on: false, tab_rounded: false, tab_name_colour: 1, tab_ping_style: 0, tab_row_round: 0.0, tab_body_round: 0.0, tab_row_gap: 1.0, tab_row_height: 9.0, tab_col_gap: 5.0 }
    }
}

impl EffectSettings {
    /// Whether `id` is one of this page's options.
    #[must_use]
    pub fn is_control(id: &str) -> bool {
        CONTROLS.iter().any(|control| control.id == id)
    }

    /// The option's value for the menu.
    #[must_use]
    pub fn value(&self, id: &str) -> Option<Value<'static>> {
        let control = CONTROLS.iter().find(|control| control.id == id)?;
        Some(match (control.kind, id) {
            (Kind::Toggle, "fx_fog_on") => Value::Toggle(self.fog_on),
            (Kind::Toggle, "fx_tint_on") => Value::Toggle(self.tint_on),
            (Kind::Toggle, "fx_vig_on") => Value::Toggle(self.vig_on),
            (Kind::Toggle, "fx_grade_on") => Value::Toggle(self.grade_on),
            (Kind::Toggle, "fx_sky_on") => Value::Toggle(self.sky_on),
            (Kind::Toggle, "fx_snd_on") => Value::Toggle(self.snd_on),
            (Kind::Toggle, "fx_snd_steps") => Value::Toggle(self.snd_kinds[0]),
            (Kind::Toggle, "fx_snd_weather") => Value::Toggle(self.snd_kinds[1]),
            (Kind::Toggle, "fx_snd_mobs") => Value::Toggle(self.snd_kinds[2]),
            (Kind::Toggle, "fx_snd_hurt") => Value::Toggle(self.snd_kinds[3]),
            (Kind::Toggle, "fx_snd_cave") => Value::Toggle(self.snd_kinds[4]),
            (Kind::Toggle, "fx_nick_on") => Value::Toggle(self.nick_on),
            (Kind::Toggle, "fx_nick_self") => Value::Toggle(self.nick_self),
            (Kind::Toggle, "fx_nick_others") => Value::Toggle(self.nick_others),
            (Kind::Toggle, "fx_tab_on") => Value::Toggle(self.tab_on),
            (Kind::Toggle, "fx_tab_health") => Value::Toggle(self.tab_health),
            (Kind::Toggle, "fx_tab_distance") => Value::Toggle(self.tab_distance),
            (Kind::Toggle, "fx_tab_anim") => Value::Toggle(self.tab_anim),
            (Kind::Toggle, "fx_tab_body_on") => Value::Toggle(self.tab_body_on),
            (Kind::Toggle, "fx_tab_rounded") => Value::Toggle(self.tab_rounded),
            (Kind::Toggle, "fx_tab_shadow") => Value::Toggle(self.tab_shadow),
            (Kind::Toggle, "fx_tab_self_top") => Value::Toggle(self.tab_self_top),
            (Kind::Toggle, "fx_tab_ping") => Value::Toggle(self.tab_ping),
            (Kind::Toggle, "fx_tab_head") => Value::Toggle(self.tab_head),
            (Kind::Toggle, "fx_tab_hat") => Value::Toggle(self.tab_hat),
            (Kind::Toggle, _) => Value::Toggle(self.blur_on),
            (Kind::Choice, "fx_tab_mode") => Value::Choice(self.tab_mode, &TAB_MODES),
            (Kind::Choice, "fx_tab_widget_color") => Value::Choice(self.tab_widget_colour, &COLOUR_NAMES),
            (Kind::Choice, "fx_tab_body_color") => Value::Choice(self.tab_body_colour, &COLOUR_NAMES),
            (Kind::Choice, "fx_tab_name_color") => Value::Choice(self.tab_name_colour, &COLOUR_NAMES),
            (Kind::Choice, "fx_tab_ping_style") => Value::Choice(self.tab_ping_style, &TAB_PING_STYLES),
            (Kind::Choice, "fx_fog_color") => Value::Choice(self.fog_colour, &COLOUR_NAMES),
            (Kind::Choice, "fx_vig_color") => Value::Choice(self.vig_colour, &COLOUR_NAMES),
            (Kind::Choice, "fx_sky_top") => Value::Choice(self.sky_top, &COLOUR_NAMES),
            (Kind::Choice, "fx_sky_bottom") => Value::Choice(self.sky_bottom, &COLOUR_NAMES),
            (Kind::Choice, _) => Value::Choice(self.tint_colour, &COLOUR_NAMES),
            (Kind::Slider { min, max, step }, _) => {
                let current = match id {
                    "fx_fog_start" => self.fog_start,
                    "fx_fog_end" => self.fog_end,
                    "fx_fog_strength" => self.fog_strength,
                    "fx_tint_strength" => self.tint_strength,
                    "fx_vig_strength" => self.vig_strength,
                    "fx_vig_size" => self.vig_size,
                    "fx_grade_sat" => self.grade_sat,
                    "fx_grade_contrast" => self.grade_contrast,
                    "fx_grade_bright" => self.grade_bright,
                    "fx_sky_strength" => self.sky_strength,
                    "fx_tab_limit" => self.tab_limit,
                    "fx_tab_anim_ms" => self.tab_anim_ms,
                    "fx_tab_widget_opacity" => self.tab_widget_opacity,
                    "fx_tab_body_opacity" => self.tab_body_opacity,
                    "fx_tab_row_round" => self.tab_row_round,
                    "fx_tab_body_round" => self.tab_body_round,
                    "fx_tab_row_gap" => self.tab_row_gap,
                    "fx_tab_row_height" => self.tab_row_height,
                    "fx_tab_col_gap" => self.tab_col_gap,
                    _ => self.blur_strength,
                };
                Value::Slider(f64::from(current), min, max, step)
            }
        })
    }

    /// Sets an option from the menu's value: a switch is on from one half, a choice is an index.
    pub fn set(&mut self, id: &str, value: f64) -> bool {
        let Some(control) = CONTROLS.iter().find(|control| control.id == id) else { return false };
        let on = value >= 0.5;
        let index = if value.is_finite() { value.max(0.0) as usize } else { 0 }.min(COLOUR_NAMES.len() - 1);
        let number = |min: f64, max: f64| if value.is_finite() { value.clamp(min, max) as f32 } else { min as f32 };
        let (min, max) = match control.kind {
            Kind::Slider { min, max, .. } => (min, max),
            _ => (0.0, 1.0),
        };
        match id {
            "fx_fog_on" => self.fog_on = on,
            "fx_fog_start" => self.fog_start = number(min, max),
            "fx_fog_end" => self.fog_end = number(min, max),
            "fx_fog_strength" => self.fog_strength = number(min, max),
            "fx_fog_color" => self.fog_colour = index,
            "fx_tint_on" => self.tint_on = on,
            "fx_tint_strength" => self.tint_strength = number(min, max),
            "fx_tint_color" => self.tint_colour = index,
            "fx_blur_on" => self.blur_on = on,
            "fx_vig_on" => self.vig_on = on,
            "fx_vig_strength" => self.vig_strength = number(min, max),
            "fx_vig_size" => self.vig_size = number(min, max),
            "fx_vig_color" => self.vig_colour = index,
            "fx_grade_on" => self.grade_on = on,
            "fx_grade_sat" => self.grade_sat = number(min, max),
            "fx_grade_contrast" => self.grade_contrast = number(min, max),
            "fx_grade_bright" => self.grade_bright = number(min, max),
            "fx_sky_on" => self.sky_on = on,
            "fx_snd_on" => self.snd_on = on,
            "fx_snd_steps" => self.snd_kinds[0] = on,
            "fx_snd_weather" => self.snd_kinds[1] = on,
            "fx_snd_mobs" => self.snd_kinds[2] = on,
            "fx_snd_hurt" => self.snd_kinds[3] = on,
            "fx_snd_cave" => self.snd_kinds[4] = on,
            "fx_nick_on" => self.nick_on = on,
            "fx_nick_self" => self.nick_self = on,
            "fx_nick_others" => self.nick_others = on,
            "fx_tab_on" => self.tab_on = on,
            "fx_tab_health" => self.tab_health = on,
            "fx_tab_distance" => self.tab_distance = on,
            "fx_tab_mode" => self.tab_mode = (if value.is_finite() { value.max(0.0) as usize } else { 0 }).min(TAB_MODES.len() - 1),
            "fx_tab_limit" => self.tab_limit = number(min, max).round(),
            "fx_tab_anim" => self.tab_anim = on,
            "fx_tab_body_on" => self.tab_body_on = on,
            "fx_tab_rounded" => self.tab_rounded = on,
            "fx_tab_anim_ms" => self.tab_anim_ms = number(min, max),
            "fx_tab_shadow" => self.tab_shadow = on,
            "fx_tab_self_top" => self.tab_self_top = on,
            "fx_tab_ping" => self.tab_ping = on,
            "fx_tab_head" => self.tab_head = on,
            "fx_tab_hat" => self.tab_hat = on,
            "fx_tab_widget_opacity" => self.tab_widget_opacity = number(min, max),
            "fx_tab_widget_color" => self.tab_widget_colour = index,
            "fx_tab_body_opacity" => self.tab_body_opacity = number(min, max),
            "fx_tab_body_color" => self.tab_body_colour = index,
            "fx_tab_name_color" => self.tab_name_colour = index,
            "fx_tab_ping_style" => self.tab_ping_style = (if value.is_finite() { value.max(0.0) as usize } else { 0 }).min(TAB_PING_STYLES.len() - 1),
            "fx_tab_row_round" => self.tab_row_round = number(min, max),
            "fx_tab_body_round" => self.tab_body_round = number(min, max),
            "fx_tab_row_gap" => self.tab_row_gap = number(min, max).round(),
            "fx_tab_row_height" => self.tab_row_height = number(min, max).round(),
            "fx_tab_col_gap" => self.tab_col_gap = number(min, max).round(),
            "fx_sky_strength" => self.sky_strength = number(min, max),
            "fx_sky_top" => self.sky_top = index,
            "fx_sky_bottom" => self.sky_bottom = index,
            _ => self.blur_strength = number(min, max),
        }
        true
    }

    /// The kinds of sound to silence, as the bits `handlers::MUTE_*`: none while Better Sounds is off.
    #[must_use]
    pub fn muted_sounds(&self) -> u8 {
        if !self.snd_on {
            return 0;
        }
        use crate::handlers::{MUTE_CAVE, MUTE_FOOTSTEPS, MUTE_HURT, MUTE_MOBS, MUTE_WEATHER};
        [MUTE_FOOTSTEPS, MUTE_WEATHER, MUTE_MOBS, MUTE_HURT, MUTE_CAVE].into_iter().zip(self.snd_kinds).filter(|(_, on)| *on).fold(0, |bits, (bit, _)| bits | bit)
    }

    /// Puts every option of one section (an effect's name) back to its default, leaving its switch where it is.
    pub fn reset_section(&mut self, section: &str) {
        let defaults = Self::default();
        for control in CONTROLS.iter().filter(|control| control.section == section) {
            // The effect's own switch is the player's choice: a reset only restores its settings.
            if control.kind == Kind::Toggle && control.label == section {
                continue;
            }
            let number = match defaults.value(control.id) {
                Some(Value::Toggle(on)) => f64::from(u8::from(on)),
                Some(Value::Slider(value, ..)) => value,
                Some(Value::Choice(at, _)) => at as f64,
                _ => continue,
            };
            self.set(control.id, number);
        }
    }

    /// Whether any effect is on.
    #[must_use]
    pub fn any(&self) -> bool {
        self.fog_on || self.tint_on || self.blur_on || self.vig_on || self.grade_on || self.sky_on
    }
}

/// A post pass: its name, where it runs among the mod's passes, whether it reads depth, and its shader.
#[derive(Clone, Copy, Debug)]
pub struct PassDef {
    pub name: &'static str,
    pub order: i32,
    pub depth: bool,
    pub source: &'static str,
}

/// Fog: `param(0)` start and `param(1)` end in blocks, `param(2)` thickness 0 to 1, `param(3..6)` the colour.
const FOG: &str = r#"
fn effect(uv: vec2<f32>) -> vec3<f32> {
    let color = scene(uv);
    let d = depth(uv);
    var dist = 4000.0;
    if d < 0.99999 {
        dist = length(world_position(uv) - frame.eye.xyz);
    }
    let t = clamp((dist - param(0u)) / max(param(1u) - param(0u), 1.0), 0.0, 1.0);
    return mix(color, vec3<f32>(param(3u), param(4u), param(5u)), t * param(2u));
}
"#;

/// Damage tint: `param(0)` how much is showing 0 to 1, `param(1..4)` the colour, `param(4)` the strength.
const TINT: &str = r#"
fn effect(uv: vec2<f32>) -> vec3<f32> {
    let color = scene(uv);
    let edge = clamp(length(uv - vec2<f32>(0.5, 0.5)) * 1.7, 0.2, 1.0);
    let amount = clamp(param(0u) * edge * param(4u), 0.0, 0.85);
    return mix(color, vec3<f32>(param(1u), param(2u), param(3u)), amount);
}
"#;

/// Motion blur: not drawn here. The host blends each frame with the one before it, keeping the share `param(0)` asks for.
const BLUR: &str = r#"
fn effect(uv: vec2<f32>) -> vec3<f32> {
    let span = vec2<f32>(param(0u), param(1u));
    var sum = scene(uv - span * 0.5);
    sum += scene(uv - span * 0.357);
    sum += scene(uv - span * 0.214);
    sum += scene(uv - span * 0.071);
    sum += scene(uv + span * 0.071);
    sum += scene(uv + span * 0.214);
    sum += scene(uv + span * 0.357);
    sum += scene(uv + span * 0.5);
    return sum * 0.125;
}
"#;

/// Vignette: `param(0)` how much of the colour the corners show 0 to 1, `param(1)` where it starts 0 to 1 from the centre,
/// `param(2..5)` the colour.
const VIGNETTE: &str = r#"
fn effect(uv: vec2<f32>) -> vec3<f32> {
    let color = scene(uv);
    let r = length((uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(1.0, 0.75)) * 1.6;
    let t = clamp((r - param(1u)) / max(1.0 - param(1u), 0.05), 0.0, 1.0);
    return mix(color, vec3<f32>(param(2u), param(3u), param(4u)), t * t * param(0u));
}
"#;

/// Colour grading: `param(0)` saturation, `param(1)` contrast and `param(2)` brightness, each 1 for no change.
const GRADE: &str = r#"
fn effect(uv: vec2<f32>) -> vec3<f32> {
    let c = scene(uv) * param(2u);
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let s = mix(vec3<f32>(l, l, l), c, param(0u));
    return clamp((s - vec3<f32>(0.5, 0.5, 0.5)) * param(1u) + vec3<f32>(0.5, 0.5, 0.5), vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 1.0, 1.0));
}
"#;

/// Custom sky: `param(0)` how much of the sky is replaced 0 to 1, `param(1..4)` the colour at the top of the screen and
/// `param(4..7)` the colour at the horizon. Only pixels that show the sky (nothing in front of them) change.
const SKY: &str = r#"
fn effect(uv: vec2<f32>) -> vec3<f32> {
    let color = scene(uv);
    if depth(uv) < 0.99999 {
        return color;
    }
    let t = smoothstep(0.0, 0.75, clamp(1.0 - uv.y, 0.0, 1.0));
    let sky = mix(vec3<f32>(param(4u), param(5u), param(6u)), vec3<f32>(param(1u), param(2u), param(3u)), t);
    return mix(color, sky, param(0u));
}
"#;

/// The passes, in the order of `Driver::wanted`.
pub const PASSES: [PassDef; 6] = [
    PassDef { name: "vantage_fog", order: 10, depth: true, source: FOG },
    PassDef { name: "vantage_tint", order: 20, depth: false, source: TINT },
    PassDef { name: "vantage_blur", order: 30, depth: false, source: BLUR },
    PassDef { name: "vantage_vignette", order: 40, depth: false, source: VIGNETTE },
    PassDef { name: "vantage_grade", order: 50, depth: false, source: GRADE },
    PassDef { name: "vantage_sky", order: 15, depth: true, source: SKY },
];

/// How long the damage tint takes to fade, in seconds.
const TINT_SECONDS: f32 = 0.7;
/// The facts the passes follow and what was last sent to the host.
#[derive(Clone, Debug, Default)]
pub struct Driver {
    /// Passes are registered once, when the first effect is switched on.
    pub registered: bool,
    /// The host refused them, which is said once.
    pub refused: bool,
    /// The combat events read so far, so a hurt is seen once.
    pub combat_after: u64,
    sent: [Option<(bool, Vec<f32>)>; 6],
    tint: f32,
}

impl Driver {
    /// The local player was hurt: the tint shows at once and fades.
    pub fn hurt(&mut self) {
        self.tint = 1.0;
    }

    /// Moves the tint on by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 0.0 };
        self.tint = (self.tint - dt / TINT_SECONDS).max(0.0);
    }

    /// Each pass's switch and parameters for these settings.
    #[must_use]
    pub fn wanted(&self, s: &EffectSettings) -> [(bool, Vec<f32>); 6] {
        let colour = |index: usize| COLOURS[index.min(COLOURS.len() - 1)];
        let [fr, fg, fb] = colour(s.fog_colour);
        let [tr, tg, tb] = colour(s.tint_colour);
        let [vr, vg, vb] = colour(s.vig_colour);
        let [sr, sg, sb] = colour(s.sky_top);
        let [hr, hg, hb] = colour(s.sky_bottom);
        [
            (s.fog_on, vec![s.fog_start, s.fog_end.max(s.fog_start + 1.0), s.fog_strength / 100.0, fr, fg, fb]),
            (s.tint_on && self.tint > 0.0, vec![self.tint, tr, tg, tb, s.tint_strength / 100.0]),
            // The game's own motion blur, at this share of a full turn of the shutter (the host reads it, nothing is drawn).
            (s.blur_on, vec![(s.blur_strength / 100.0).clamp(0.0, 1.0)]),
            (s.vig_on, vec![s.vig_strength / 100.0, s.vig_size / 100.0, vr, vg, vb]),
            (s.grade_on, vec![s.grade_sat / 100.0, s.grade_contrast / 100.0, s.grade_bright / 100.0]),
            (s.sky_on, vec![s.sky_strength / 100.0, sr, sg, sb, hr, hg, hb]),
        ]
    }

    /// The updates to send: each pass whose switch or parameters differ from what the host has.
    pub fn changes(&mut self, s: &EffectSettings) -> Vec<(&'static str, bool, Vec<f32>)> {
        let mut out = Vec::new();
        for (i, want) in self.wanted(s).into_iter().enumerate() {
            if self.sent[i].as_ref() != Some(&want) {
                out.push((PASSES[i].name, want.0, want.1.clone()));
                self.sent[i] = Some(want);
            }
        }
        out
    }

    /// Forgets what was sent, because the host dropped its passes (a new connection) and they are registered again.
    pub fn reset(&mut self) {
        self.registered = false;
        self.sent = Default::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_option_reads_and_writes_by_its_id() {
        let mut s = EffectSettings::default();
        for control in CONTROLS {
            let before = s.value(control.id).expect("a value");
            match control.kind {
                Kind::Toggle => {
                    assert!(s.set(control.id, 1.0));
                    assert!(matches!(s.value(control.id), Some(Value::Toggle(true))));
                }
                Kind::Slider { min, max, .. } => {
                    assert!(s.set(control.id, 1.0e9));
                    assert!(matches!(s.value(control.id), Some(Value::Slider(v, ..)) if v == max));
                    s.set(control.id, -1.0e9);
                    assert!(matches!(s.value(control.id), Some(Value::Slider(v, ..)) if v == min));
                }
                Kind::Choice => {
                    assert!(s.set(control.id, 99.0));
                    assert!(matches!(s.value(control.id), Some(Value::Choice(i, names)) if i == names.len() - 1));
                }
            }
            let _ = before;
        }
        assert!(!s.set("fx_nope", 1.0) && s.value("fx_nope").is_none());
    }

    #[test]
    fn a_hurt_shows_the_tint_at_once_and_it_fades_out() {
        let s = EffectSettings { tint_on: true, ..EffectSettings::default() };
        let mut driver = Driver::default();
        assert!(!driver.wanted(&s)[1].0, "nothing shows before a hurt");
        driver.hurt();
        assert!(driver.wanted(&s)[1].0 && driver.wanted(&s)[1].1[0] == 1.0);
        driver.step(0.35);
        let half = driver.wanted(&s)[1].1[0];
        assert!(half > 0.3 && half < 0.7, "{half}");
        for _ in 0..4 {
            driver.step(0.25);
        }
        assert!(!driver.wanted(&s)[1].0, "gone when it has faded");
    }

    #[test]
    fn only_the_changes_are_sent() {
        let s = EffectSettings { fog_on: true, ..EffectSettings::default() };
        let mut driver = Driver::default();
        assert_eq!(driver.changes(&s).len(), 6, "the first call tells every pass its state");
        assert!(driver.changes(&s).is_empty(), "nothing changed");
        let thicker = EffectSettings { fog_strength: 90.0, ..s };
        let sent = driver.changes(&thicker);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0, "vantage_fog");
        driver.reset();
        assert_eq!(driver.changes(&thicker).len(), 6, "a reset sends everything again");
    }

    #[test]
    fn the_fog_stays_a_proper_range_when_the_ends_cross() {
        let s = EffectSettings { fog_on: true, fog_start: 100.0, fog_end: 20.0, ..EffectSettings::default() };
        let params = &Driver::default().wanted(&s)[0].1;
        assert!(params[1] > params[0]);
    }
}

#[cfg(test)]
mod reset_tests {
    use super::*;

    #[test]
    fn a_section_goes_back_to_its_defaults_but_keeps_its_switch() {
        let mut s = EffectSettings::default();
        s.set("fx_vig_on", 1.0);
        s.set("fx_vig_strength", 90.0);
        s.set("fx_vig_size", 20.0);
        s.set("fx_vig_color", 4.0);
        s.set("fx_tint_strength", 10.0);
        s.reset_section("Vignette");
        let d = EffectSettings::default();
        assert!(s.vig_on, "the switch stays as it was");
        assert_eq!((s.vig_strength, s.vig_size, s.vig_colour), (d.vig_strength, d.vig_size, d.vig_colour));
        assert_eq!(s.tint_strength, 10.0, "another effect is left alone");
        // A section whose switch is not named like the section (Better Sounds' kinds) resets its kinds.
        s.set("fx_snd_on", 1.0);
        s.set("fx_snd_steps", 1.0);
        s.reset_section("Better Sounds");
        assert!(s.snd_on && s.snd_kinds == [false; 5]);
    }

    #[test]
    fn nick_hider_and_tab_editor_start_off_with_their_options_ready() {
        let d = EffectSettings::default();
        assert!(!d.nick_on && !d.tab_on, "both wait for their switch");
        assert!(d.nick_self && !d.nick_others, "hiding your own name is the first thing it does");
        assert!(d.tab_health && d.tab_distance);
        let mut s = d.clone();
        s.set("fx_tab_on", 1.0);
        s.set("fx_tab_health", 0.0);
        s.reset_section("Tab list");
        assert!(s.tab_on && s.tab_health, "a reset restores the options, not the switch");
    }

    #[test]
    fn the_tab_list_options_set_clamp_and_reset() {
        let d = EffectSettings::default();
        assert_eq!((d.tab_mode, d.tab_limit, d.tab_anim, d.tab_anim_ms), (0, 80.0, true, 400.0), "OneClient's defaults");
        let mut s = d.clone();
        s.set("fx_tab_mode", 1.0);
        s.set("fx_tab_limit", 500.0);
        s.set("fx_tab_anim_ms", -5.0);
        s.set("fx_tab_widget_color", 99.0);
        assert_eq!(s.tab_mode, 1);
        assert_eq!((s.tab_limit, s.tab_anim_ms), (80.0, 0.0), "values stay inside their slider's range");
        assert_eq!(s.tab_widget_colour, COLOUR_NAMES.len() - 1);
        s.set("fx_tab_mode", 9.0);
        assert_eq!(s.tab_mode, TAB_MODES.len() - 1, "a choice stays inside its list");
        assert!(matches!(s.value("fx_tab_mode"), Some(Value::Choice(1, names)) if names == TAB_MODES));
        s.reset_section("Tab list");
        assert_eq!((s.tab_mode, s.tab_limit, s.tab_anim_ms, s.tab_widget_colour), (d.tab_mode, d.tab_limit, d.tab_anim_ms, d.tab_widget_colour));
    }

    #[test]
    fn colour_grading_starts_with_a_visible_default() {
        let d = EffectSettings::default();
        assert!(d.grade_sat > 100.0 || d.grade_contrast > 100.0);
    }
}
