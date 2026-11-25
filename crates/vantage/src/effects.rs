//! Screen effects drawn by post passes: a fog of your own colour and distance, a tint when you are hurt and a blur that
//! follows how fast the view turns. Each is a pass the host runs after the scene; this module holds the settings, the
//! shaders and the small state that turns the game's facts into the passes' parameters.

use serde::{Deserialize, Serialize};

use crate::menu::Value;

/// The colours an effect can take, by name.
pub const COLOUR_NAMES: [&str; 8] = ["Sky", "White", "Grey", "Black", "Red", "Orange", "Green", "Purple"];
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
pub const CONTROLS: [Control; 10] = [
    Control { id: "fx_fog_on", label: "Fog", help: "Fades the distance into a colour of your choice.", section: "Fog", kind: Kind::Toggle },
    Control { id: "fx_fog_start", label: "Starts at", help: "Blocks from you where the fog begins.", section: "Fog", kind: slider(0.0, 200.0, 2.0) },
    Control { id: "fx_fog_end", label: "Full at", help: "Blocks from you where the fog is as thick as it gets.", section: "Fog", kind: slider(8.0, 400.0, 4.0) },
    Control { id: "fx_fog_strength", label: "Thickness (%)", help: "How much of the colour the thickest fog shows.", section: "Fog", kind: slider(0.0, 100.0, 5.0) },
    Control { id: "fx_fog_color", label: "Colour", help: "", section: "Fog", kind: Kind::Choice },
    Control { id: "fx_tint_on", label: "Damage tint", help: "Flashes the edges of the screen when you are hurt.", section: "Damage tint", kind: Kind::Toggle },
    Control { id: "fx_tint_strength", label: "Strength (%)", help: "", section: "Damage tint", kind: slider(10.0, 100.0, 5.0) },
    Control { id: "fx_tint_color", label: "Colour", help: "", section: "Damage tint", kind: Kind::Choice },
    Control { id: "fx_blur_on", label: "Motion blur", help: "Smears the view in the direction you turn it.", section: "Motion blur", kind: Kind::Toggle },
    Control { id: "fx_blur_strength", label: "Strength (%)", help: "", section: "Motion blur", kind: slider(10.0, 100.0, 5.0) },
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
}

impl Default for EffectSettings {
    fn default() -> Self {
        Self { fog_on: false, fog_start: 24.0, fog_end: 96.0, fog_strength: 60.0, fog_colour: 0, tint_on: false, tint_strength: 60.0, tint_colour: 4, blur_on: false, blur_strength: 50.0 }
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
            (Kind::Toggle, _) => Value::Toggle(self.blur_on),
            (Kind::Choice, "fx_fog_color") => Value::Choice(self.fog_colour, &COLOUR_NAMES),
            (Kind::Choice, _) => Value::Choice(self.tint_colour, &COLOUR_NAMES),
            (Kind::Slider { min, max, step }, _) => {
                let current = match id {
                    "fx_fog_start" => self.fog_start,
                    "fx_fog_end" => self.fog_end,
                    "fx_fog_strength" => self.fog_strength,
                    "fx_tint_strength" => self.tint_strength,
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
            _ => self.blur_strength = number(min, max),
        }
        true
    }

    /// Whether any effect is on.
    #[must_use]
    pub fn any(&self) -> bool {
        self.fog_on || self.tint_on || self.blur_on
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

/// Motion blur: `param(0..2)` the smear across the whole sample span, in screen widths and heights.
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

/// The passes, in the order of `Driver::wanted`.
pub const PASSES: [PassDef; 3] = [
    PassDef { name: "vantage_fog", order: 10, depth: true, source: FOG },
    PassDef { name: "vantage_tint", order: 20, depth: false, source: TINT },
    PassDef { name: "vantage_blur", order: 30, depth: false, source: BLUR },
];

/// How long the damage tint takes to fade, in seconds.
const TINT_SECONDS: f32 = 0.7;
/// A turn of this many degrees is a screen width.
const BLUR_DEGREES: f32 = 90.0;
/// How long the shutter is open at full strength, in seconds: a turn smears over the part of it that passes.
const SHUTTER_SECONDS: f32 = 1.0 / 10.0;
/// How quickly the smear follows the turn, in seconds: long enough that one jolt is not a streak.
const BLUR_FOLLOW_SECONDS: f32 = 0.08;

/// The facts the passes follow and what was last sent to the host.
#[derive(Clone, Debug, Default)]
pub struct Driver {
    /// Passes are registered once, when the first effect is switched on.
    pub registered: bool,
    /// The host refused them, which is said once.
    pub refused: bool,
    /// The combat events read so far, so a hurt is seen once.
    pub combat_after: u64,
    sent: [Option<(bool, Vec<f32>)>; 3],
    tint: f32,
    view: Option<[f32; 2]>,
    /// How fast the view turns, in screen widths and heights a second, smoothed.
    blur: [f32; 2],
}

impl Driver {
    /// The local player was hurt: the tint shows at once and fades.
    pub fn hurt(&mut self) {
        self.tint = 1.0;
    }

    /// Moves the tint and the blur on by `dt` seconds. `view` is the yaw and pitch in degrees, when they are known.
    pub fn step(&mut self, dt: f32, view: Option<[f32; 2]>) {
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 0.0 };
        self.tint = (self.tint - dt / TINT_SECONDS).max(0.0);
        let turn = match (view, self.view) {
            (Some([yaw, pitch]), Some([last_yaw, last_pitch])) => {
                let wrap = |d: f32| (d + 180.0).rem_euclid(360.0) - 180.0;
                [wrap(yaw - last_yaw), pitch - last_pitch]
            }
            _ => [0.0, 0.0],
        };
        self.view = view;
        // How fast it turns, in screens a second, followed over a few hundredths of a second whatever the frame rate: a frame
        // at 1,500 a second turns hardly at all, but the smear is the speed times how long the shutter is open.
        let rate = if dt > 1e-4 { [-turn[0] / dt / BLUR_DEGREES, -turn[1] / dt / (BLUR_DEGREES * 0.56)] } else { [0.0, 0.0] };
        let follow = 1.0 - (-dt / BLUR_FOLLOW_SECONDS).exp();
        for (blur, target) in self.blur.iter_mut().zip(rate) {
            *blur += (target - *blur) * follow;
        }
    }

    /// Each pass's switch and parameters for these settings.
    #[must_use]
    pub fn wanted(&self, s: &EffectSettings) -> [(bool, Vec<f32>); 3] {
        let colour = |index: usize| COLOURS[index.min(COLOURS.len() - 1)];
        let [fr, fg, fb] = colour(s.fog_colour);
        let [tr, tg, tb] = colour(s.tint_colour);
        let shutter = s.blur_strength / 100.0 * SHUTTER_SECONDS;
        let smear = [(self.blur[0] * shutter).clamp(-0.25, 0.25), (self.blur[1] * shutter).clamp(-0.25, 0.25)];
        let blurring = s.blur_on && smear[0].abs() + smear[1].abs() > 0.0005;
        [
            (s.fog_on, vec![s.fog_start, s.fog_end.max(s.fog_start + 1.0), s.fog_strength / 100.0, fr, fg, fb]),
            (s.tint_on && self.tint > 0.0, vec![self.tint, tr, tg, tb, s.tint_strength / 100.0]),
            (blurring, vec![smear[0], smear[1]]),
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
        driver.step(0.35, None);
        let half = driver.wanted(&s)[1].1[0];
        assert!(half > 0.3 && half < 0.7, "{half}");
        for _ in 0..4 {
            driver.step(0.25, None);
        }
        assert!(!driver.wanted(&s)[1].0, "gone when it has faded");
    }

    #[test]
    fn the_blur_follows_the_turn_of_the_view_and_settles_when_it_stops() {
        let s = EffectSettings { blur_on: true, ..EffectSettings::default() };
        let mut driver = Driver::default();
        driver.step(0.016, Some([10.0, 0.0]));
        assert!(!driver.wanted(&s)[2].0, "the first reading has nothing to compare with");
        driver.step(0.016, Some([40.0, 0.0]));
        let smear = driver.wanted(&s)[2].clone();
        assert!(smear.0 && smear.1[0] < 0.0, "a turn to the right smears to the left: {smear:?}");
        // The yaw wraps round 360 without a jump.
        let mut wrap = Driver::default();
        wrap.step(0.016, Some([359.0, 0.0]));
        wrap.step(0.016, Some([1.0, 0.0]));
        assert!(wrap.wanted(&s)[2].1[0].abs() < 0.05, "a two degree turn, not a 358 degree one");
        for _ in 0..30 {
            driver.step(0.016, Some([40.0, 0.0]));
        }
        assert!(!driver.wanted(&s)[2].0, "it settles once the view is still");
    }

    #[test]
    fn the_blur_depends_on_how_fast_the_view_turns_not_on_the_frame_rate() {
        let s = EffectSettings { blur_on: true, ..EffectSettings::default() };
        // The same turn of 90 degrees a second, seen at 60 and at 1,500 frames a second.
        let smear_at = |fps: f32| {
            let mut driver = Driver::default();
            let dt = 1.0 / fps;
            let mut yaw = 0.0;
            for _ in 0..(fps as usize) / 2 {
                yaw += 90.0 * dt;
                driver.step(dt, Some([yaw, 0.0]));
            }
            driver.wanted(&s)[2].1[0].abs()
        };
        let (slow, fast) = (smear_at(60.0), smear_at(1500.0));
        assert!(slow > 0.01 && fast > 0.01, "a turn shows at any frame rate: {slow} {fast}");
        assert!((slow - fast).abs() / slow < 0.15, "and by the same amount: {slow} {fast}");
        // A faster turn smears more, and a slower one less.
        let mut driver = Driver::default();
        for i in 0..40 {
            driver.step(0.016, Some([i as f32 * 4.0, 0.0]));
        }
        assert!(driver.wanted(&s)[2].1[0].abs() > slow);
    }

    #[test]
    fn only_the_changes_are_sent() {
        let s = EffectSettings { fog_on: true, ..EffectSettings::default() };
        let mut driver = Driver::default();
        assert_eq!(driver.changes(&s).len(), 3, "the first call tells every pass its state");
        assert!(driver.changes(&s).is_empty(), "nothing changed");
        let thicker = EffectSettings { fog_strength: 90.0, ..s };
        let sent = driver.changes(&thicker);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0, "vantage_fog");
        driver.reset();
        assert_eq!(driver.changes(&thicker).len(), 3, "a reset sends everything again");
    }

    #[test]
    fn the_fog_stays_a_proper_range_when_the_ends_cross() {
        let s = EffectSettings { fog_on: true, fog_start: 100.0, fog_end: 20.0, ..EffectSettings::default() };
        let params = &Driver::default().wanted(&s)[0].1;
        assert!(params[1] > params[0]);
    }
}
