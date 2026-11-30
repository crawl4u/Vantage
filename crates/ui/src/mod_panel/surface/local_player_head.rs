//! Read-only host identity bindings and validation for local portrait images.

use serde_json::{Map, Value};

/// The admitted local player name, or the neutral fallback name.
pub const NAME: &str = "#local_player_name";
/// The host-owned local portrait texture, or an empty texture when unavailable.
pub const HEAD: &str = "#local_player_head";
/// The head the first-party menu draws: the local player's, or the default skin's while there is none. Always set.
pub const MENU_HEAD: &str = "#menu_player_head";
/// Whether the admitted local skin has a usable portrait.
pub const AVAILABLE: &str = "#local_player_head_available";
/// Whether the surface should show its own neutral artwork.
pub const UNAVAILABLE: &str = "#local_player_head_unavailable";
/// The binding of the head of the player at index `n` of the server's player list, as the host numbers the rows it
/// hands the mod: the portrait texture of that row, or an empty texture while the row has none.
pub const ROSTER_HEAD_PREFIX: &str = "#roster_head_";

/// The binding naming the head of player list row `row`.
#[must_use]
pub fn roster_head(row: usize) -> String {
    format!("{ROSTER_HEAD_PREFIX}{row}")
}

/// Whether `name` is a roster head binding: the prefix and a row number.
#[must_use]
pub fn is_roster_head(name: &str) -> bool {
    name.strip_prefix(ROSTER_HEAD_PREFIX).is_some_and(|row| !row.is_empty() && row.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Neutral name shown when the host has no usable local identity.
pub const DEFAULT_NAME: &str = "Player";

/// Requires the reserved host texture binding and excludes arbitrary texture sources.
pub(super) fn validate(control: &Map<String, Value>) -> Result<(), String> {
    // Existing pack images keep their texture contract. Local identity images opt in
    // through the reserved binding and cannot mix it with another texture source.
    if !control
        .get("bindings")
        .and_then(Value::as_array)
        .is_some_and(|bindings| {
            bindings
                .iter()
                .any(|binding| matches!(binding.get("binding_name").and_then(Value::as_str), Some(HEAD | MENU_HEAD)) || binding.get("binding_name").and_then(Value::as_str).is_some_and(is_roster_head))
        })
    {
        return Ok(());
    }
    for (key, value) in control {
        if key.starts_with("texture") && !(key == "texture" && value.as_str() == Some("")) {
            return Err("surface images require the host local player head".into());
        }
    }
    let bindings = control
        .get("bindings")
        .and_then(Value::as_array)
        .ok_or("surface images require the host local player head binding")?;
    let mut texture = false;
    for binding in bindings {
        let source = binding
            .get("binding_name")
            .and_then(Value::as_str)
            .ok_or("surface image binding source is missing")?;
        let target = binding
            .get("binding_name_override")
            .and_then(Value::as_str)
            .unwrap_or(source);
        match target {
            "#texture" if (source == HEAD || source == MENU_HEAD || is_roster_head(source)) && !texture => texture = true,
            "#visible" | "#alpha" | "#color" | "#size" | "#offset" => {}
            _ => return Err("surface image binding target is unsupported".into()),
        }
    }
    if !texture {
        return Err("surface images require the host local player head binding".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn roster_heads_are_host_textures_named_by_row() {
        assert_eq!(roster_head(12), "#roster_head_12");
        assert!(is_roster_head("#roster_head_0") && is_roster_head("#roster_head_79"));
        for name in ["#roster_head_", "#roster_head_x", "#roster_head_1a", "#roster_headers", "roster_head_1", "#local_player_head"] {
            assert!(!is_roster_head(name), "{name}");
        }
        let image = json!({"type":"image","bindings":[{"binding_name":roster_head(3),"binding_name_override":"#texture"}]});
        validate(image.as_object().unwrap()).unwrap();
        let mut forged = image.clone();
        forged["texture"] = json!("arbitrary/path");
        assert!(validate(forged.as_object().unwrap()).is_err(), "a roster head image takes no other texture");
        let other = json!({"type":"image","bindings":[{"binding_name":"#roster_head_x","binding_name_override":"#texture"}]});
        assert!(validate(other.as_object().unwrap()).is_ok(), "a name that is no roster head is not a host texture, so it is an ordinary image binding");
    }

    #[test]
    fn local_player_head_allows_only_host_texture_and_presentation_bindings() {
        let image = json!({"type":"image","bindings":[
            {"binding_name":HEAD,"binding_name_override":"#texture"},
            {"binding_name":AVAILABLE,"binding_name_override":"#visible"}
        ]});
        validate(image.as_object().unwrap()).unwrap();
        for property in ["texture", "texture_file_system", "texture_path"] {
            let mut invalid = image.clone();
            invalid[property] = json!("arbitrary/path");
            assert!(validate(invalid.as_object().unwrap()).is_err());
        }
        for target in ["#texture", "#texture_file_system", "#texture_path"] {
            let mut invalid = image.clone();
            invalid["bindings"].as_array_mut().unwrap().push(json!({
                "binding_name":"#arbitrary_texture", "binding_name_override":target
            }));
            assert!(validate(invalid.as_object().unwrap()).is_err());
        }
        let mut invalid = image.clone();
        invalid["bindings"][0]["binding_name_override"] = json!("#texture_path");
        assert!(validate(invalid.as_object().unwrap()).is_err());
        validate(
            json!({"type":"image","texture":"textures/ui/original"})
                .as_object()
                .unwrap(),
        )
        .unwrap();
    }
}
