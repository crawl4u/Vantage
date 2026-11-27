//! The Vantage title screen: the mod menu's look on the start screen. A column of rounded, see-through buttons under
//! the logo (Singleplayer, Multiplayer, Realms, the mod menu, and a row of Settings and the Mod API), a Quickplay
//! panel of recent worlds and servers on the left, the player and their account on the right, over the panorama.
//! Everything it opens is a screen the Java menus already draw.

use launcher::menu::{
    MenuAction, MenuScreen, MenuView, auth::AuthState, settings_options::menu_style::MenuStyle, settings_sections::SettingSection,
};
use ui::IconRef;
use ui_engine::engine::screen::PaintError;

use crate::{
    CharacterPreview, focus,
    paint::{Bounds, Canvas},
    rounded,
    theme::{BODY, TEXT, Type},
};

/// Sizes in design pixels at a 720 pixel high window; the screen scales them with the window.
const COLUMN: f32 = 288.0;
const BUTTON: f32 = 38.0;
const GAP: f32 = 8.0;
const LOGO_HEIGHT: f32 = 100.0;
/// The face of the mod menu: Poppins Medium, installed into the font catalog under this name by the UI.
const MENU_FACE: &str = "mod_panel_display";
const RADIUS: f32 = 7.0;
const PANEL: f32 = 232.0;
const ROW: f32 = 46.0;
/// The side panels need this much width; narrower windows keep the column alone.
const WIDE: f32 = 980.0;
const MARGIN: f32 = 26.0;

/// The colours of the screen: the mod menu's dark glass and purple.
const GLASS: [u8; 4] = [14, 16, 24, 178];
const GLASS_HOT: [u8; 4] = [40, 36, 66, 214];
const EDGE: [u8; 4] = [255, 255, 255, 44];
const ACCENT: [u8; 4] = [139, 92, 246, 255];
const MUTED: [u8; 4] = [178, 182, 205, 255];

/// Whether the Vantage title is the one chosen.
pub(super) fn selected(view: &MenuView) -> bool {
    view.settings_options.menu_style() == MenuStyle::Vantage
}

/// Where every part of the title sits for a window `width` by `height` logical pixels.
struct Layout {
    scale: f32,
    logo: Bounds,
    /// Singleplayer, Multiplayer, Realms and the mod menu.
    big: [Bounds; 4],
    /// Settings and the Mod API.
    small: [Bounds; 2],
    quickplay: Bounds,
    account: Bounds,
    character: Bounds,
    side: [Bounds; 3],
    footer: [f32; 2],
    toggle: Bounds,
    sides: bool,
}

impl Layout {
    fn new(width: f32, height: f32, ratio: f32) -> Self {
        let s = (height / 720.0).clamp(0.7, 2.4);
        let centre = (width / 2.0).round();
        let total = LOGO_HEIGHT + 22.0 + 4.0 * BUTTON + 3.0 * GAP + GAP + BUTTON;
        let top = ((height - total * s) / 2.0 - 8.0 * s).max(8.0 * s).round();
        let logo_h = LOGO_HEIGHT * s;
        // Over the column and narrower than it, as OneClient's mark and name stand over theirs.
        let logo_w = (logo_h * ratio).min(COLUMN * s * 0.62);
        let logo_h = logo_w / ratio;
        let x = centre - COLUMN * s / 2.0;
        let first = top + (LOGO_HEIGHT + 22.0) * s;
        let rect = |x: f32, y: f32, w: f32, h: f32| [x, y, x + w, y + h];
        let big = [0.0, 1.0, 2.0, 3.0].map(|k| rect(x, first + k * (BUTTON + GAP) * s, COLUMN * s, BUTTON * s));
        let row = first + 4.0 * (BUTTON + GAP) * s;
        let half = (COLUMN - GAP) / 2.0 * s;
        let sides = width >= WIDE * (height / 720.0).clamp(0.7, 2.4).min(1.0);
        let panel = PANEL * s;
        let margin = MARGIN * s;
        let right = width - margin - panel;
        let account = rect(right, first, panel, 44.0 * s);
        Self {
            scale: s,
            logo: rect(centre - logo_w / 2.0, top + (LOGO_HEIGHT * s - logo_h) / 2.0, logo_w, logo_h),
            big,
            small: [rect(x, row, half, BUTTON * s), rect(x + half + GAP * s, row, half, BUTTON * s)],
            quickplay: rect(margin, first, panel, 40.0 * s + 3.0 * ROW * s + 12.0 * s),
            account,
            character: rect(right + panel * 0.5 - 62.0 * s, account[1] - 190.0 * s, 124.0 * s, 180.0 * s),
            side: [0.0, 1.0, 2.0].map(|k| rect(right, first + (44.0 + GAP) * s + k * (36.0 + GAP) * s, panel, 36.0 * s)),
            footer: [14.0 * s, height - 24.0 * s],
            toggle: rect(centre - 90.0 * s, height - 34.0 * s, 180.0 * s, 24.0 * s),
            sides,
        }
    }
}

/// The label style for a text `px` design pixels tall at the layout's scale.
fn text(canvas: &Canvas<'_>, px: f32, scale: f32) -> Type {
    let size = px * scale / canvas.rem.max(f32::EPSILON);
    Type { size, line: size * 1.25, ..BODY }
}

/// A button: dark glass with a thin edge that turns purple under the pointer. With no action it is dimmed.
fn button(canvas: &mut Canvas<'_>, view: &MenuView, b: Bounds, label: &str, action: Option<MenuAction>, scale: f32, strong: bool) -> Result<(), PaintError> {
    let state = canvas.interaction(view, action);
    let lit = action.is_some() && (state.hovered || state.focused);
    let radius = RADIUS * scale;
    rounded::fill(canvas, b, radius, if lit { GLASS_HOT } else { GLASS })?;
    rounded::ring(canvas, b, radius, if lit || strong { 1.4 * scale } else { 1.0 * scale }, if lit { ACCENT } else if strong { [139, 92, 246, 150] } else { EDGE })?;
    let style = text(canvas, 15.0, scale);
    let colour = if action.is_some() { TEXT } else { MUTED };
    canvas.text_centred(label, b, style, colour, true)?;
    if let Some(action) = action {
        canvas.hit(action, b)?;
    }
    Ok(())
}

/// What the Quickplay panel lists: the worlds first and then the servers played last, each with a line under it and
/// the action that starts it.
fn recent(view: &MenuView) -> Vec<(String, String, MenuAction)> {
    let mut rows: Vec<(String, String, MenuAction)> = view
        .local_worlds
        .iter()
        .enumerate()
        .take(3)
        .map(|(index, world)| (world.name.clone(), format!("{} · {}", world.game_mode, world.date), MenuAction::PlayLocalWorld(index)))
        .collect();
    let mut servers: Vec<(usize, &launcher::menu::SavedServer)> = view.servers.iter().enumerate().collect();
    servers.sort_by_key(|(_, server)| std::cmp::Reverse(server.last_joined_unix));
    rows.extend(servers.into_iter().map(|(index, server)| (server.name.clone(), server.address.clone(), MenuAction::PlaySaved(index))));
    rows.truncate(3);
    rows
}

/// Draws the Vantage title and returns where the player's character stands for the adapter to draw.
pub(crate) fn draw(canvas: &mut Canvas<'_>, view: &MenuView, size: [f32; 2]) -> Result<Option<CharacterPreview>, PaintError> {
    let ratio = canvas.title_artwork.map_or(3.2, icon_ratio).max(0.5);
    let layout = Layout::new(size[0], size[1], ratio);
    let s = layout.scale;
    // Every label of the screen is set in the menu's own face.
    let previous_face = canvas.face_name.replace(MENU_FACE);
    let result = draw_screen(canvas, view, size, &layout);
    canvas.face_name = previous_face;
    result
}

fn draw_screen(canvas: &mut Canvas<'_>, view: &MenuView, size: [f32; 2], layout: &Layout) -> Result<Option<CharacterPreview>, PaintError> {
    let s = layout.scale;
    let screen = canvas.begin_focus_region(focus::SCREEN, [0.0, 0.0, size[0], size[1]], None, true)?;
    canvas.focus_delegate(Some(MenuAction::Navigate(MenuScreen::Play)), None);
    match canvas.title_artwork {
        Some(icon) => canvas.icon_ref(icon, layout.logo)?,
        None => {
            let style = text(canvas, 44.0, s);
            canvas.text_centred(launcher::PRODUCT_NAME, layout.logo, style, TEXT, true)?;
        }
    }
    let go = |screen: MenuScreen| Some(MenuAction::Navigate(screen));
    for (b, label, action, strong) in [
        (layout.big[0], "Singleplayer", go(MenuScreen::Play), false),
        (layout.big[1], "Multiplayer", go(MenuScreen::Servers), false),
        (layout.big[2], "Realms", go(MenuScreen::Social), false),
        // The mod menu itself: it opens over the title once the game hands the screen to it; until then it opens the
        // list of mod files, which the small button beside Settings also does.
        (layout.big[3], "Mods", Some(MenuAction::OpenSettingsSection(SettingSection::Mods.definition().index)), true),
    ] {
        button(canvas, view, b, label, action, s, strong)?;
    }
    button(canvas, view, layout.small[0], "Settings", go(MenuScreen::Settings), s, false)?;
    button(canvas, view, layout.small[1], "Mod API", Some(MenuAction::OpenSettingsSection(SettingSection::Mods.definition().index)), s, false)?;
    let mut character = None;
    if layout.sides {
        quickplay(canvas, view, layout)?;
        character = account(canvas, view, layout)?;
    }
    // The version, and the switch to the next menu style.
    let version = format!("{} {}", launcher::PRODUCT_NAME, launcher::PRODUCT_VERSION);
    let style = text(canvas, 12.0, s);
    canvas.text_line(&version, layout.footer, size[0] * 0.5, style, MUTED)?;
    let (index, value) = view.settings_options.menu_style_switch();
    button(
        canvas,
        view,
        layout.toggle,
        &format!("Menu style: {}", view.settings_options.menu_style().label()),
        Some(MenuAction::SettingsOption(index, value)),
        s * 0.8,
        false,
    )?;
    canvas.end_focus_region(screen);
    Ok(character)
}

/// The Quickplay panel: a heading and the recent worlds and servers, one press from playing.
fn quickplay(canvas: &mut Canvas<'_>, view: &MenuView, layout: &Layout) -> Result<(), PaintError> {
    let s = layout.scale;
    let b = layout.quickplay;
    rounded::fill(canvas, b, RADIUS * s, GLASS)?;
    rounded::ring(canvas, b, RADIUS * s, 1.0 * s, EDGE)?;
    let head = [b[0] + 14.0 * s, b[1], b[2] - 14.0 * s, b[1] + 40.0 * s];
    let style = text(canvas, 14.0, s);
    canvas.text_line("Quickplay", [head[0], head[1] + 12.0 * s], head[2] - head[0], style, TEXT)?;
    let rows = recent(view);
    if rows.is_empty() {
        let row = [b[0] + 8.0 * s, b[1] + 44.0 * s, b[2] - 8.0 * s, b[1] + (44.0 + ROW) * s];
        return button(canvas, view, row, "Create a world", Some(MenuAction::Navigate(MenuScreen::Play)), s * 0.9, false);
    }
    for (n, (name, line, action)) in rows.into_iter().enumerate() {
        let y = b[1] + (44.0 + n as f32 * ROW) * s;
        let row = [b[0] + 8.0 * s, y, b[2] - 8.0 * s, y + (ROW - 6.0) * s];
        let state = canvas.interaction(view, Some(action));
        if state.hovered || state.focused {
            rounded::fill(canvas, row, RADIUS * s * 0.8, GLASS_HOT)?;
            rounded::ring(canvas, row, RADIUS * s * 0.8, 1.2 * s, ACCENT)?;
        }
        let name_style = text(canvas, 14.0, s);
        let line_style = text(canvas, 11.0, s);
        let room = row[2] - row[0] - 20.0 * s;
        canvas.text_line(&name, [row[0] + 10.0 * s, row[1] + 6.0 * s], room, name_style, TEXT)?;
        canvas.text_line(&line, [row[0] + 10.0 * s, row[1] + 24.0 * s], room, line_style, MUTED)?;
        canvas.hit(action, row)?;
    }
    Ok(())
}

/// The player's character with the account under it, and the social, inbox and wardrobe buttons.
fn account(canvas: &mut Canvas<'_>, view: &MenuView, layout: &Layout) -> Result<Option<CharacterPreview>, PaintError> {
    let s = layout.scale;
    let (label, action) = match view.auth_state {
        AuthState::SignedOut | AuthState::Failed(_) => ("Sign in".to_owned(), MenuAction::StartSignIn),
        _ => (view.display_name.clone(), MenuAction::OpenAccounts),
    };
    button(canvas, view, layout.account, &label, Some(action), s, false)?;
    let unread = view.feeds.home.inbox_unread;
    let inbox = if unread == 0 { "Inbox".to_owned() } else { format!("Inbox ({})", unread.min(99)) };
    let go = |screen| Some(MenuAction::Navigate(screen));
    button(canvas, view, layout.side[0], "Social", go(MenuScreen::Friends), s * 0.95, false)?;
    button(canvas, view, layout.side[1], &inbox, go(MenuScreen::Inbox), s * 0.95, false)?;
    button(canvas, view, layout.side[2], "Wardrobe", go(MenuScreen::DressingRoom), s * 0.95, false)?;
    let stage = layout.character;
    Ok(Some(CharacterPreview { control: stage, clip: stage }))
}

fn icon_ratio(icon: IconRef) -> f32 {
    f32::from(icon.uv[2] - icon.uv[0]) / f32::from((icon.uv[3] - icon.uv[1]).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(inner: Bounds, outer: Bounds) -> bool {
        inner[0] >= outer[0] - 0.01 && inner[1] >= outer[1] - 0.01 && inner[2] <= outer[2] + 0.01 && inner[3] <= outer[3] + 0.01
    }

    #[test]
    fn everything_sits_inside_the_window_at_common_sizes() {
        for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0), (2560.0, 1440.0), (1024.0, 600.0), (800.0, 600.0)] {
            let layout = Layout::new(w, h, 3.2);
            let window = [0.0, 0.0, w, h];
            let mut parts = layout.big.to_vec();
            parts.extend(layout.small);
            parts.push(layout.logo);
            parts.push(layout.toggle);
            if layout.sides {
                parts.extend([layout.quickplay, layout.account, layout.character]);
                parts.extend(layout.side);
            }
            for part in parts {
                assert!(inside(part, window), "{part:?} leaves {w}x{h}");
            }
        }
    }

    #[test]
    fn the_column_is_centred_and_its_buttons_do_not_overlap() {
        let layout = Layout::new(1280.0, 720.0, 3.2);
        for b in layout.big.iter().chain(&layout.small) {
            assert!(b[0] >= 640.0 - COLUMN / 2.0 - 1.0 && b[2] <= 640.0 + COLUMN / 2.0 + 1.0);
        }
        for pair in layout.big.windows(2) {
            assert!(pair[0][3] < pair[1][1]);
        }
        assert!(layout.big[3][3] < layout.small[0][1]);
        assert!(layout.small[0][2] < layout.small[1][0]);
        assert!(layout.logo[3] <= layout.big[0][1], "the logo stays above the first button");
    }

    #[test]
    fn the_side_panels_leave_the_column_clear() {
        let layout = Layout::new(1280.0, 720.0, 3.2);
        assert!(layout.sides);
        assert!(layout.quickplay[2] < layout.big[0][0]);
        assert!(layout.account[0] > layout.big[0][2]);
        // A narrow window keeps the column alone.
        assert!(!Layout::new(800.0, 720.0, 3.2).sides);
    }
}
