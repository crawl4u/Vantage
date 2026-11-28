//! The Java-style Realms screen, laid out as Java Edition lays its Realms list out: a title with a Join Realm button at
//! the top, a scrolling list of 305-pixel entries 36 pixels apart (icon, name, owner or state, player count) and two rows
//! of buttons under it. The selected entry is boxed in grey and Play, Leave Realm and Add Realm act on the Realms
//! service the Bedrock Realms tab uses.

use launcher::menu::{MenuAction, MenuRealmCard, MenuView, auth::AuthState, realm_membership};
use ui_engine::engine::screen::PaintError;

use super::{button, font, unit};
use crate::{
    focus,
    paint::{Bounds, Canvas, SpriteScrollbar},
    theme::TEXT,
};

/// Sizes in Java pixels.
const ENTRY_WIDTH: f32 = 305.0;
const ENTRY_STEP: f32 = 36.0;
const ICON: f32 = 32.0;
const HEADER: f32 = 44.0;
const FOOTER: f32 = 64.0;
const TITLE_TOP: f32 = 18.0;
const JOIN_TOP: f32 = 12.0;
const JOIN_WIDTH: f32 = 74.0;
const TEXT_HEIGHT: f32 = 8.0;
const LIST_PADDING: f32 = 4.0;
const SEPARATOR: f32 = 2.0;
const BUTTON_HEIGHT: f32 = 20.0;
const WIDE: f32 = 150.0;
const FIRST_ROW: f32 = 12.0;
const SECOND_ROW: f32 = 36.0;
const SCROLLBAR_WIDTH: f32 = 6.0;
const SCROLLBAR_OFFSET: f32 = 164.0;
const SCROLLER_MIN: f32 = 32.0;
const DIM: [u8; 4] = [16, 16, 16, 170];
const LIST_SHADE: [u8; 4] = [0, 0, 0, 90];
const GREY: [u8; 4] = [128, 128, 128, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const ICON_FILL: [u8; 4] = [38, 38, 38, 255];
const RED: [u8; 4] = [255, 85, 85, 255];
/// The scroll area's key.
const SCROLL_KEY: &str = "java_realms";

/// The Realm the buttons act on: the picked one when it exists, else the first.
fn chosen(view: &MenuView) -> Option<usize> {
    view.feeds
        .selected_realm
        .filter(|index| *index < view.realms.len())
        .or_else(|| (!view.realms.is_empty()).then_some(0))
}

/// The second line of an entry: what is wrong with the Realm, else who owns it.
fn caption(realm: &MenuRealmCard) -> (String, [u8; 4]) {
    if realm.expired {
        ("Your subscription has expired".to_owned(), RED)
    } else if !realm.state.eq_ignore_ascii_case("open") {
        (format!("Realm is {}", realm.state.to_lowercase()), RED)
    } else if realm.member && !realm.owner.is_empty() {
        (realm.owner.clone(), GREY)
    } else if realm.days_left > 0 {
        (format!("{} days left", realm.days_left), GREY)
    } else {
        (String::new(), GREY)
    }
}

/// Draws `text` with its top left at `at`, in Java's font or else the client's.
fn put(canvas: &mut Canvas<'_>, text: &str, at: [f32; 2], unit: f32, colour: [u8; 4], room: f32) -> Result<(), PaintError> {
    if font::draw(canvas, text, at, unit, colour, true)?.is_some() {
        return Ok(());
    }
    let style = button::label_style(canvas, unit);
    canvas.text_line(text, [at[0], at[1] - unit], room, style, colour)?;
    Ok(())
}

/// Draws the Java Realms screen.
pub(crate) fn draw(canvas: &mut Canvas<'_>, view: &MenuView, size: [f32; 2]) -> Result<(), PaintError> {
    let unit = unit(view, canvas, size);
    let java_width = (size[0] / unit).ceil();
    let java_height = size[1] / unit;
    let centre = (java_width / 2.0).floor();
    canvas.fill([0.0, 0.0, size[0], size[1]], DIM)?;
    let screen = canvas.begin_focus_region(focus::SCREEN, [0.0, 0.0, size[0], size[1]], None, true)?;
    canvas.focus_delegate(Some(MenuAction::AddBack), None);
    let viewport = [0.0, HEADER * unit, size[0], size[1] - FOOTER * unit];
    canvas.fill(viewport, LIST_SHADE)?;
    let signed_in = view.auth_state == AuthState::Authenticated;
    let picked = chosen(view);
    list(canvas, view, viewport, centre, picked, signed_in, unit)?;
    separators(canvas, size, unit)?;
    button::label_centred(
        canvas,
        "Realms",
        [0.0, TITLE_TOP * unit, size[0], (TITLE_TOP + TEXT_HEIGHT) * unit],
        unit,
        TEXT,
    )?;
    let join = signed_in.then_some(MenuAction::RealmMembership(realm_membership::Action::Open));
    let place = |x: f32, top: f32, width: f32| [x, top, x + width, top + BUTTON_HEIGHT].map(|value| value * unit);
    button::draw(canvas, view, place(centre - 100.0 - JOIN_WIDTH, JOIN_TOP, JOIN_WIDTH), "Join Realm", join, unit)?;
    let realm = picked.and_then(|index| view.realms.get(index));
    let play = realm.zip(picked).filter(|(realm, _)| realm.can_play()).map(|(_, index)| MenuAction::PlayRealm(index));
    let leave = realm.and_then(MenuRealmCard::leave_id).map(MenuAction::LeaveRealmDialog);
    let top = java_height - FOOTER;
    for (bounds, label, action) in [
        (place(centre - 155.0, top + FIRST_ROW, WIDE), "Play", play),
        (place(centre + 5.0, top + FIRST_ROW, WIDE), "Leave Realm", leave),
        (place(centre - 155.0, top + SECOND_ROW, WIDE), "Add Realm", join),
        (place(centre + 5.0, top + SECOND_ROW, WIDE), "Back", Some(MenuAction::AddBack)),
    ] {
        button::draw(canvas, view, bounds, label, action, unit)?;
    }
    canvas.end_focus_region(screen);
    Ok(())
}

/// The header and footer's inner edges, from Java's separator sprites.
fn separators(canvas: &mut Canvas<'_>, size: [f32; 2], unit: f32) -> Result<(), PaintError> {
    for (name, top) in [("header_separator.png", (HEADER - SEPARATOR) * unit), ("footer_separator.png", size[1] - FOOTER * unit)] {
        let key = crate::images::java::key(name);
        let Some([width, _]) = canvas.java_sprite_size(&key) else {
            continue;
        };
        let tile = (width * unit).max(1.0);
        let mut x = 0.0;
        while x < size[0] {
            canvas.sprite(&key, [x, top, (x + tile).min(size[0]), top + SEPARATOR * unit], [255; 4])?;
            x += tile;
        }
    }
    Ok(())
}

/// The scrolling list of Realm entries.
fn list(canvas: &mut Canvas<'_>, view: &MenuView, viewport: Bounds, centre: f32, picked: Option<usize>, signed_in: bool, unit: f32) -> Result<(), PaintError> {
    let content = (LIST_PADDING * 2.0 + view.realms.len() as f32 * ENTRY_STEP) * unit;
    let max = (content - (viewport[3] - viewport[1])).max(0.0);
    if let Some(offset) = canvas.offsets.get_mut(SCROLL_KEY) {
        *offset = offset.min(max);
    }
    canvas.sprite_scrollbar = Some(SpriteScrollbar {
        track: crate::images::java::key("sprites/widget/scroller_background.png"),
        thumb: crate::images::java::key("sprites/widget/scroller.png"),
        x: (centre + SCROLLBAR_OFFSET) * unit,
        width: SCROLLBAR_WIDTH * unit,
        min_thumb: SCROLLER_MIN * unit,
    });
    let scroll = canvas.begin_scroll(SCROLL_KEY, viewport)?;
    let left = centre - (ENTRY_WIDTH / 2.0).floor();
    for (index, realm) in view.realms.iter().enumerate() {
        let y = viewport[1] / unit + LIST_PADDING + index as f32 * ENTRY_STEP;
        let bounds = [left, y, left + ENTRY_WIDTH, y + ENTRY_STEP - 4.0].map(|value| value * unit);
        let bounds = [bounds[0], bounds[1] - scroll.offset, bounds[2], bounds[3] - scroll.offset];
        entry(canvas, view, realm, index, picked == Some(index), bounds, unit)?;
    }
    if view.realms.is_empty() {
        let message = if signed_in { "No Realms yet. Join one to start." } else { "Sign in to see your Realms." };
        put(canvas, message, [(centre - 80.0) * unit, viewport[1] + (LIST_PADDING + 8.0) * unit], unit, GREY, 200.0 * unit)?;
    }
    canvas.end_scroll(scroll, content)
}

/// One entry: its box, icon, name, caption and player count.
fn entry(canvas: &mut Canvas<'_>, view: &MenuView, realm: &MenuRealmCard, index: usize, selected: bool, bounds: Bounds, unit: f32) -> Result<(), PaintError> {
    let select = MenuAction::SelectRealm(index);
    let state = canvas.interaction(view, Some(select));
    if selected {
        let outer = [bounds[0] - 2.0 * unit, bounds[1] - 2.0 * unit, bounds[2] + 2.0 * unit, bounds[3] + 2.0 * unit];
        canvas.fill(outer, GREY)?;
        canvas.fill([outer[0] + unit, outer[1] + unit, outer[2] - unit, outer[3] - unit], BLACK)?;
    } else if state.hovered || state.focused {
        canvas.fill(bounds, [255, 255, 255, 24])?;
    }
    let icon = [bounds[0], bounds[1], bounds[0] + ICON * unit, bounds[1] + ICON * unit];
    canvas.fill(icon, ICON_FILL)?;
    canvas.sprite(&crate::images::java::key(java_resource_pack::menu_files::UNKNOWN_WORLD_ICON), icon, [255; 4])?;
    let text_left = bounds[0] + (ICON + 3.0) * unit;
    let right_edge = bounds[2] - 4.0 * unit;
    put(canvas, &realm.name, [text_left, bounds[1] + unit], unit, TEXT, right_edge - text_left)?;
    let (line, colour) = caption(realm);
    if !line.is_empty() {
        put(canvas, &line, [text_left, bounds[1] + 12.0 * unit], unit, colour, right_edge - text_left)?;
    }
    if realm.can_play() && realm.max_players > 0 {
        let players = format!("{}/{}", realm.online_players, realm.max_players);
        let width = crate::images::java::font().and_then(|font| font::width_with(&font, &players)).unwrap_or(players.len() as f32 * 6.0) * unit;
        put(canvas, &players, [right_edge - width, bounds[1] + unit], unit, GREY, width + unit)?;
    }
    canvas.hit(select, bounds)?;
    if realm.can_play() {
        super::worlds::play_arrow(canvas, view, MenuAction::PlayRealm(index), state.hovered || state.focused, icon, unit)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, state: &str, expired: bool, member: bool) -> MenuRealmCard {
        MenuRealmCard {
            name: name.to_owned(),
            state: state.to_owned(),
            target: String::new(),
            address: String::new(),
            owner: "Owner".to_owned(),
            online_players: 1,
            max_players: 10,
            days_left: 5,
            expired,
            member,
        }
    }

    #[test]
    fn an_expired_or_closed_realm_says_so_and_an_open_one_names_its_owner() {
        assert_eq!(caption(&card("A", "open", true, false)).0, "Your subscription has expired");
        assert_eq!(caption(&card("A", "closed", false, false)).0, "Realm is closed");
        assert_eq!(caption(&card("A", "open", false, true)).0, "Owner");
        assert_eq!(caption(&card("A", "open", false, false)).0, "5 days left");
    }

    #[test]
    fn the_buttons_act_on_the_picked_realm_or_the_first() {
        let mut view = MenuView::new(true, "P".into());
        assert_eq!(chosen(&view), None);
        view.realms.replace(vec![card("A", "open", false, false), card("B", "open", false, false)]);
        assert_eq!(chosen(&view), Some(0));
        view.feeds.selected_realm = Some(1);
        assert_eq!(chosen(&view), Some(1));
        view.feeds.selected_realm = Some(9);
        assert_eq!(chosen(&view), Some(0), "a stale pick falls back to the first");
    }
}
