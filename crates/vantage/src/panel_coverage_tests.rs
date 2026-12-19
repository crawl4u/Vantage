//! Every control the menu draws reads a real setting and writes it back.

use crate::config::Settings;
use crate::menu::Value;
use crate::menu_controls::{CONTROLS, Kind};
use crate::panel::{PanelState, value};

/// What kind of value the menu shows for a control of `kind`.
fn shows(kind: Kind, shown: &Value<'_>) -> bool {
    matches!(
        (kind, shown),
        (Kind::Toggle, Value::Toggle(_))
            | (Kind::Slider, Value::Slider(..))
            | (Kind::Choice, Value::Choice(..))
            | (Kind::Keybind, Value::Key(_))
            | (Kind::Text, Value::Text(_))
    )
}

/// The shown value as text, to compare two readings.
fn text(shown: &Value<'_>) -> String {
    match shown {
        Value::Toggle(on) => on.to_string(),
        Value::Slider(current, ..) => current.to_string(),
        Value::Choice(current, _) => current.to_string(),
        Value::Key(key) | Value::Text(key) => (*key).to_owned(),
        Value::Button(label) => format!("{label:?}"),
    }
}

/// A value for the control that differs from the one it shows, or `None` when it has no choice.
fn other(shown: &Value<'_>) -> Option<f32> {
    match shown {
        Value::Toggle(on) => Some(if *on { 0.0 } else { 1.0 }),
        Value::Slider(current, min, max, _) => {
            let far = if (current - max).abs() > (current - min).abs() {
                max
            } else {
                min
            };
            ((far - current).abs() > f64::EPSILON).then_some(*far as f32)
        }
        Value::Choice(current, options) => {
            (options.len() > 1).then_some(((current + 1) % options.len()) as f32)
        }
        _ => None,
    }
}

/// The controls that edit state the player makes rather than a setting: the pages, buttons and the profile, waypoint
/// and effect lists, which have their own tests.
fn is_action(id: &str) -> bool {
    id.starts_with("tab_")
        || id.starts_with("dd_")
        || id.starts_with("opt_")
        || id.starts_with("lay_")
        || id.starts_with("flt_")
}

#[test]
fn every_toggle_slider_and_choice_shows_its_setting() {
    let settings = Settings::default();
    let state = PanelState::default();
    let missing: Vec<String> = CONTROLS
        .iter()
        .filter(|(kind, id, _)| {
            matches!(
                kind,
                Kind::Toggle | Kind::Slider | Kind::Choice | Kind::Keybind
            ) && !is_action(id)
        })
        .filter(|(kind, id, _)| !shows(*kind, &value(&settings, &state, id)))
        .map(|(kind, id, label)| format!("{id} ({kind:?}, {label})"))
        .collect();
    assert!(
        missing.is_empty(),
        "controls the menu draws without a value of their own:\n{}",
        missing.join("\n")
    );
}

#[test]
fn every_toggle_slider_and_choice_changes_its_setting() {
    let mut idle = Vec::new();
    let mut tried = 0;
    for (kind, id, label) in CONTROLS.iter().filter(|(kind, id, _)| {
        matches!(kind, Kind::Toggle | Kind::Slider | Kind::Choice) && !is_action(id)
    }) {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        let Some(sent) = other(&value(&settings, &state, id)) else {
            continue;
        };
        tried += 1;
        let before = settings.to_json();
        let shown = text(&value(&settings, &state, id));
        // A choice is made the way the pages make it: press it to open its list, then pick a row.
        if *kind == Kind::Choice {
            state.event(&mut settings, &format!("choose_{id}"), 1.0);
            state.event(&mut settings, &format!("pick_{}", sent as usize), 1.0);
        } else {
            state.event(&mut settings, id, sent);
        }
        let after = text(&value(&settings, &state, id));
        if settings.to_json() == before && shown == after {
            idle.push(format!("{id} ({kind:?}, {label}) ignored {sent}"));
        }
    }
    assert!(tried > 300, "only {tried} controls were pressed");
    assert!(
        idle.is_empty(),
        "controls that do nothing when pressed:\n{}",
        idle.join("\n")
    );
}
