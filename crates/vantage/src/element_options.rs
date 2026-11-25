//! Which options belong to which HUD element, so each element's Layout and Style pages list only what it has.
//!
//! The pages come from shared documents: Armor's and Chunk info's options sit on every Layout page, and the
//! CPS, speed, stopwatch, playtime, reach and saturation options share Style documents. This table says whose
//! each of those is.

use crate::config::Element;

/// Options that belong to certain elements only: `(option ids, the elements that have them)`. An option not
/// listed belongs to every element whose page lists it.
const OWNED: &[(&[&str], &[Element])] = &[
    (&["armor_horizontal", "armor_side", "armor_gap", "armor_helmet", "armor_chest", "armor_legs", "armor_boots", "armor_held", "armor_split"], &[Element::Armor]),
    (&["show_chunk", "show_inchunk", "show_sub", "sub_range", "active_color"], &[Element::Chunk, Element::Slime, Element::Monument]),
    (&["cps_mode", "bar_color", "gp_cps_avg", "gp_cps_max", "gp_cps_total"], &[Element::Cps]),
    (&["speed_unit", "speed_decimals", "speed_vertical"], &[Element::Speed]),
    (&["key_sw_pause", "key_sw_reset", "stopwatch_keep"], &[Element::Stopwatch]),
    (&["smart"], &[Element::Fps, Element::Ping, Element::Slime, Element::Monument, Element::Armor]),
    (&["playtime_format", "playtime_world"], &[Element::Playtime]),
    (&["reach_hide_zero", "reach_highlight", "reach_highlight_color"], &[Element::Reach]),
    (&["sat_overlay", "sat_hunger", "sat_potential", "sat_inverse", "sat_color", "sat_layout"], &[Element::Food]),
];

/// Whether option `id` is one of `element`'s: false for an option that belongs to other elements only.
#[must_use]
pub fn applies(element: Element, id: &str) -> bool {
    let id = id.strip_prefix("choose_").unwrap_or(id);
    OWNED.iter().find(|(ids, _)| ids.contains(&id)).is_none_or(|(_, owners)| owners.contains(&element))
}

/// A line of explanation under an option's name, for the options whose label alone does not say enough.
#[must_use]
pub fn help(id: &str) -> Option<&'static str> {
    let id = id.strip_prefix("choose_").unwrap_or(id);
    Some(match id {
        "labels" => "Writes the name before the value, such as \"FPS: 60\".",
        "shadow" => "Draws a dark shadow behind the text so it reads on any background.",
        "smart" => "Colours the value by how good it is: green for healthy, red for poor.",
        "chroma_on" => "Cycles the text through the colours of the rainbow.",
        "brackets" => "Puts the value in square brackets.",
        "reverse" => "Shows the value before its name.",
        "background" => "Draws a box behind the element.",
        "rounded" => "Rounds the corners of the box.",
        "box_border" => "Draws an outline around the box.",
        "auto_width" => "Sizes the box to its text instead of a fixed width.",
        "cps_mode" => "Which buttons the counter counts.",
        "gp_cps_avg" => "Also shows your average clicks per second.",
        "gp_cps_max" => "Also shows your highest clicks per second.",
        "gp_cps_total" => "Also shows how many clicks you have made.",
        "speed_unit" => "The unit your speed is shown in.",
        "speed_vertical" => "Counts up and down movement as well as sideways.",
        "stopwatch_keep" => "Keeps the time when you leave the world.",
        "playtime_world" => "Counts only the time spent in the current world.",
        "reach_highlight" => "Colours the distance when your hit was close to the limit.",
        "reach_hide_zero" => "Hides the element until you land a hit.",
        "sat_overlay" => "Draws the saturation on the game's own hunger bar.",
        "co_horizontal" => "Puts the coordinates side by side on one line.",
        "co_decimal" => "How many decimals the coordinates show.",
        "potion_horizontal" => "Lays the effects out in a row.",
        "potion_icons" => "Shows each effect's icon.",
        "potion_blink" => "Makes an effect flash when it is about to run out.",
        "potion_hide_vanilla" => "Hides the game's own effect icons.",
        "inv_grid" => "Draws the lines between slots.",
        "waila_details" => "When the details line shows.",
        "armor_split" => "Gives each piece its own box.",
        "armor_held" => "Also shows the item in your hand.",
        "sub_range" => "Shows the range of heights the subchunk covers.",
        "active_color" => "The colour of a value that is on.",
        "gp_name_no_bg" => "Hides the dark box behind a nametag.",
        "gp_name_self" => "Shows your own nametag too.",
        _ => return crate::effects::CONTROLS.iter().find(|c| c.id == id).map(|c| c.help).filter(|help| !help.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_option_listed_for_certain_elements_applies_to_those_only() {
        assert!(applies(Element::Cps, "cps_mode") && !applies(Element::Fps, "cps_mode"));
        assert!(applies(Element::Armor, "armor_gap") && !applies(Element::Fps, "choose_armor_side"));
        assert!(applies(Element::Chunk, "show_chunk") && !applies(Element::Cps, "show_chunk"));
        assert!(applies(Element::Fps, "labels"), "an unlisted option applies everywhere its page lists it");
        assert!(applies(Element::Fps, "smart") && !applies(Element::Cps, "smart") && !applies(Element::Keystrokes, "smart"));
    }

    #[test]
    fn no_option_is_listed_for_two_owners_groups() {
        let mut seen = std::collections::HashSet::new();
        for (ids, _) in OWNED {
            for id in *ids {
                assert!(seen.insert(*id), "{id} is listed twice");
            }
        }
    }
}
