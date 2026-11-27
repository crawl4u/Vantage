//! The Vantage title screen: the mod menu's look on the start screen. A column of rounded, see-through buttons under
//! the logo (Singleplayer, Multiplayer, Realms, and a row of Settings and Mods), a Quickplay panel of recent worlds
//! and servers on the left, the player and their account on the right, a row of small square buttons at the top right
//! and the Mod API square at the bottom, over the panorama. Everything it opens is a screen the Java menus draw.

use launcher::menu::{
    MenuAction, MenuScreen, MenuView, auth::AuthState, settings_options::menu_style::MenuStyle, settings_sections::SettingSection,
};
use ui::IconRef;
use ui_engine::engine::screen::PaintError;
use vantage_gui::icon_art::Art;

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
/// The side of the square buttons, and how far the corner rows keep from the window edge.
const SQUARE: f32 = 34.0;
const EDGE_GAP: f32 = 18.0;

/// The colours of the screen: the mod menu's dark glass and purple.
const GLASS: [u8; 4] = [14, 16, 24, 178];
const GLASS_HOT: [u8; 4] = [40, 36, 66, 214];
const EDGE: [u8; 4] = [255, 255, 255, 44];
const ACCENT: [u8; 4] = [139, 92, 246, 255];
const MUTED: [u8; 4] = [178, 182, 205, 255];
const DANGER: [u8; 4] = [239, 82, 82, 255];

/// Whether the Vantage title is the one chosen.
pub(super) fn selected(view: &MenuView) -> bool {
    view.settings_options.menu_style() == MenuStyle::Vantage
}

/// Where every part of the title sits for a window `width` by `height` logical pixels.
struct Layout {
    scale: f32,
    logo: Bounds,
    /// Singleplayer, Multiplayer and Realms.
    big: [Bounds; 3],
    /// Settings and Mods, side by side.
    small: [Bounds; 2],
    quickplay: Bounds,
    account: Bounds,
    character: Bounds,
    side: [Bounds; 2],
    /// The square buttons along the top right: menu style, inbox, fullscreen and quit.
    corner: [Bounds; 4],
    /// The Mod API square at the bottom centre.
    api: Bounds,
    /// The small mark at the bottom left, the version beside it and the notice line at the bottom right.
    brand: Bounds,
    version: [f32; 2],
    notice_y: f32,
    sides: bool,
}

impl Layout {
    fn new(width: f32, height: f32, ratio: f32) -> Self {
        let s = (height / 720.0).clamp(0.7, 2.4);
        let centre = (width / 2.0).round();
        let total = LOGO_HEIGHT + 22.0 + 3.0 * BUTTON + 2.0 * GAP + GAP + BUTTON;
        let top = ((height - total * s) / 2.0 - 8.0 * s).max(8.0 * s).round();
        let logo_h = LOGO_HEIGHT * s;
        // Over the column and narrower than it, as OneClient's mark and name stand over theirs.
        let logo_w = (logo_h * ratio).min(COLUMN * s * 0.62);
        let logo_h = logo_w / ratio;
        let x = centre - COLUMN * s / 2.0;
        let first = top + (LOGO_HEIGHT + 22.0) * s;
        let rect = |x: f32, y: f32, w: f32, h: f32| [x, y, x + w, y + h];
        let big = [0.0, 1.0, 2.0].map(|k| rect(x, first + k * (BUTTON + GAP) * s, COLUMN * s, BUTTON * s));
        let row = first + 3.0 * (BUTTON + GAP) * s;
        let half = (COLUMN - GAP) / 2.0 * s;
        let sides = width >= WIDE * (height / 720.0).clamp(0.7, 2.4).min(1.0);
        let panel = PANEL * s;
        let margin = MARGIN * s;
        let right = width - margin - panel;
        let account = rect(right, first, panel, 44.0 * s);
        let sq = SQUARE * s;
        let edge = EDGE_GAP * s;
        let step = sq + 6.0 * s;
        let corner = [0.0, 1.0, 2.0, 3.0].map(|k| rect(width - edge - sq - (3.0 - k) * step, edge, sq, sq));
        let brand_h = 40.0 * s;
        let brand_w = brand_h * ratio.min(2.0);
        Self {
            scale: s,
            logo: rect(centre - logo_w / 2.0, top + (LOGO_HEIGHT * s - logo_h) / 2.0, logo_w, logo_h),
            big,
            small: [rect(x, row, half, BUTTON * s), rect(x + half + GAP * s, row, half, BUTTON * s)],
            quickplay: rect(margin, first, panel, 44.0 * s + 3.0 * ROW * s + 8.0 * s),
            account,
            character: rect(right + panel * 0.5 - 62.0 * s, account[1] - 190.0 * s, 124.0 * s, 180.0 * s),
            side: [0.0, 1.0].map(|k| rect(right + k * (panel + GAP * s) / 2.0, first + (44.0 + GAP) * s, (panel - GAP * s) / 2.0, 36.0 * s)),
            corner,
            api: rect(centre - sq * 0.6, height - edge - sq * 1.2, sq * 1.2, sq * 1.2),
            brand: rect(edge, height - edge - brand_h, brand_w, brand_h),
            version: [edge + brand_w + 10.0 * s, height - edge - 22.0 * s],
            notice_y: height - edge - 14.0 * s,
            sides,
        }
    }
}

/// The label style for a text `px` design pixels tall at the layout's scale.
fn text(canvas: &Canvas<'_>, px: f32, scale: f32) -> Type {
    let size = px * scale / canvas.rem.max(f32::EPSILON);
    Type { size, line: size * 1.25, ..BODY }
}

/// The glass and edge of a control, lit under the pointer or with the keyboard focus.
fn plate(canvas: &mut Canvas<'_>, b: Bounds, scale: f32, lit: bool, tint: Option<[u8; 4]>) -> Result<(), PaintError> {
    let radius = RADIUS * scale;
    rounded::fill(canvas, b, radius, if lit { GLASS_HOT } else { GLASS })?;
    let edge = if lit { tint.unwrap_or(ACCENT) } else { EDGE };
    rounded::ring(canvas, b, radius, if lit { 1.4 * scale } else { 1.0 * scale }, edge)
}

/// The square `size` pixels wide centred in `b`.
fn centred(b: Bounds, size: f32) -> Bounds {
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    [cx - size / 2.0, cy - size / 2.0, cx + size / 2.0, cy + size / 2.0]
}

/// A button with an icon at its left and the label in the middle. With no action it is dimmed.
fn button(canvas: &mut Canvas<'_>, view: &MenuView, b: Bounds, art: Art, label: &str, action: Option<MenuAction>, scale: f32) -> Result<(), PaintError> {
    let state = canvas.interaction(view, action);
    let lit = action.is_some() && (state.hovered || state.focused);
    plate(canvas, b, scale, lit, None)?;
    let tint = if action.is_none() { MUTED } else if lit { ACCENT } else { TEXT };
    let size = (b[3] - b[1]) * 0.46;
    let slot = [b[0] + 14.0 * scale, b[1], b[0] + 14.0 * scale + size, b[3]];
    rounded::icon(canvas, art, centred(slot, size), tint)?;
    let style = text(canvas, 15.0, scale);
    // The label is centred in the room right of the icon, so a narrow button never runs it over the icon.
    let room = [slot[2] + 4.0 * scale, b[1], b[2] - 6.0 * scale, b[3]];
    canvas.text_centred(label, room, style, if action.is_some() { TEXT } else { MUTED }, true)?;
    if let Some(action) = action {
        canvas.hit(action, b)?;
    }
    Ok(())
}

/// A small square button holding only an icon; returns whether it is hovered so the caller can show its name.
fn square(canvas: &mut Canvas<'_>, view: &MenuView, b: Bounds, art: Art, action: MenuAction, scale: f32, danger: bool) -> Result<bool, PaintError> {
    let state = canvas.interaction(view, Some(action));
    let lit = state.hovered || state.focused;
    plate(canvas, b, scale, lit, danger.then_some(DANGER))?;
    let tint = if danger { DANGER } else if lit { ACCENT } else { TEXT };
    rounded::icon(canvas, art, centred(b, (b[2] - b[0]) * 0.52), tint)?;
    canvas.hit(action, b)?;
    Ok(state.hovered)
}

/// A name in a small glass label by `b`: below it, or above when `above`, kept inside the window.
fn tooltip(canvas: &mut Canvas<'_>, b: Bounds, label: &str, scale: f32, above: bool, width: f32) -> Result<(), PaintError> {
    let style = text(canvas, 12.0, scale);
    let w = canvas.measure(label, style)? + 20.0 * scale;
    let h = 26.0 * scale;
    let x = (((b[0] + b[2]) - w) / 2.0).clamp(6.0 * scale, (width - w - 6.0 * scale).max(6.0 * scale));
    let y = if above { b[1] - h - 6.0 * scale } else { b[3] + 6.0 * scale };
    let tip = [x, y, x + w, y + h];
    rounded::fill(canvas, tip, 6.0 * scale, [10, 11, 18, 235])?;
    rounded::ring(canvas, tip, 6.0 * scale, 1.0 * scale, EDGE)?;
    canvas.text_centred(label, tip, style, TEXT, true)
}

/// One Quickplay row: its name, the line under it, what starts it and the icon of its kind.
type Recent = (String, String, MenuAction, Art);

/// What the Quickplay panel lists: the worlds first and then the servers played last.
fn recent(view: &MenuView) -> Vec<Recent> {
    let mut rows: Vec<Recent> = view
        .local_worlds
        .iter()
        .enumerate()
        .take(3)
        .map(|(index, world)| (world.name.clone(), format!("{} · {}", world.game_mode, world.date), MenuAction::PlayLocalWorld(index), Art::Cube))
        .collect();
    let mut servers: Vec<(usize, &launcher::menu::SavedServer)> = view.servers.iter().enumerate().collect();
    servers.sort_by_key(|(_, server)| std::cmp::Reverse(server.last_joined_unix));
    rows.extend(servers.into_iter().map(|(index, server)| (server.name.clone(), server.address.clone(), MenuAction::PlaySaved(index), Art::Globe)));
    rows.truncate(3);
    rows
}

/// Draws the Vantage title and returns where the player's character stands for the adapter to draw.
pub(crate) fn draw(canvas: &mut Canvas<'_>, view: &MenuView, size: [f32; 2]) -> Result<Option<CharacterPreview>, PaintError> {
    let ratio = canvas.title_artwork.map_or(3.2, icon_ratio).max(0.5);
    let layout = Layout::new(size[0], size[1], ratio);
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
    let mods = MenuAction::OpenSettingsSection(SettingSection::Mods.definition().index);
    for (b, art, label, action) in [
        (layout.big[0], Art::User, "Singleplayer", go(MenuScreen::Play)),
        (layout.big[1], Art::Globe, "Multiplayer", go(MenuScreen::Servers)),
        (layout.big[2], Art::Diamond, "Realms", go(MenuScreen::Social)),
        (layout.small[0], Art::Settings, "Settings", go(MenuScreen::Settings)),
        // The mod menu itself: it opens over the title once the game hands the screen to it; until then it opens the
        // list of mod files, which the cube at the bottom also does.
        (layout.small[1], Art::DefaultMod, "Mods", Some(mods)),
    ] {
        button(canvas, view, b, art, label, action, s)?;
    }
    let mut character = None;
    if layout.sides {
        quickplay(canvas, view, layout)?;
        character = account(canvas, view, layout)?;
    }
    // The brand at the bottom left, and the notice at the bottom right.
    if let Some(icon) = canvas.title_artwork {
        canvas.icon_ref(icon, layout.brand)?;
    }
    let version = format!("{} {}", launcher::PRODUCT_NAME, launcher::PRODUCT_VERSION);
    let style = text(canvas, 12.0, s);
    canvas.text_line(&version, layout.version, size[0] * 0.3, style, MUTED)?;
    let notice = "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.";
    let small = text(canvas, 10.0, s);
    let width = canvas.measure(notice, small)?;
    if size[0] >= 1100.0 * s.min(1.0) {
        canvas.text_line(notice, [size[0] - width - EDGE_GAP * s, layout.notice_y], width + 4.0, small, MUTED)?;
    }
    // The square buttons: menu style, inbox, fullscreen and quit, then the Mod API.
    let (index, value) = view.settings_options.menu_style_switch();
    let style_name = format!("Menu style: {}", view.settings_options.menu_style().label());
    let unread = view.feeds.home.inbox_unread;
    let inbox = if unread == 0 { "Inbox".to_owned() } else { format!("Inbox ({})", unread.min(99)) };
    let fullscreen = if view.fullscreen { "Leave fullscreen" } else { "Fullscreen" };
    let corner = [
        (Art::Creeper, MenuAction::SettingsOption(index, value), style_name, false),
        (Art::Bell, MenuAction::Navigate(MenuScreen::Inbox), inbox, false),
        (Art::Expand, MenuAction::SettingsFullscreen(!view.fullscreen), fullscreen.to_owned(), false),
        (Art::Close, MenuAction::OpenExitDialog, "Quit".to_owned(), true),
    ];
    let mut tips = Vec::new();
    for (b, (art, action, name, danger)) in layout.corner.into_iter().zip(corner) {
        if square(canvas, view, b, art, action, s, danger)? {
            tips.push((b, name, false));
        }
    }
    if square(canvas, view, layout.api, Art::Cube, mods, s, false)? {
        tips.push((layout.api, "Mod API".to_owned(), true));
    }
    if layout.sides && view.feeds.account_menu_open {
        account_menu(canvas, view, layout, size)?;
    }
    for (b, name, above) in tips {
        tooltip(canvas, b, &name, s, above, size[0])?;
    }
    canvas.end_focus_region(screen);
    Ok(character)
}

/// The Quickplay panel: a heading button and the recent worlds and servers, one press from playing.
fn quickplay(canvas: &mut Canvas<'_>, view: &MenuView, layout: &Layout) -> Result<(), PaintError> {
    let s = layout.scale;
    let b = layout.quickplay;
    rounded::fill(canvas, b, RADIUS * s, GLASS)?;
    rounded::ring(canvas, b, RADIUS * s, 1.0 * s, EDGE)?;
    let head = [b[0] + 6.0 * s, b[1] + 6.0 * s, b[2] - 6.0 * s, b[1] + 38.0 * s];
    let play = MenuAction::Navigate(MenuScreen::Play);
    let state = canvas.interaction(view, Some(play));
    if state.hovered || state.focused {
        rounded::fill(canvas, head, RADIUS * s * 0.8, GLASS_HOT)?;
    }
    let style = text(canvas, 14.0, s);
    rounded::icon(canvas, Art::Diamond, centred([head[0] + 6.0 * s, head[1], head[0] + 26.0 * s, head[3]], 16.0 * s), ACCENT)?;
    canvas.text_line("Quickplay", [head[0] + 34.0 * s, head[1] + 8.0 * s], head[2] - head[0] - 60.0 * s, style, TEXT)?;
    rounded::icon(canvas, Art::ChevronRight, centred([head[2] - 26.0 * s, head[1], head[2] - 6.0 * s, head[3]], 14.0 * s), MUTED)?;
    canvas.hit(play, head)?;
    let rows = recent(view);
    if rows.is_empty() {
        let row = [b[0] + 6.0 * s, b[1] + 44.0 * s, b[2] - 6.0 * s, b[1] + (44.0 + ROW - 6.0) * s];
        return button(canvas, view, row, Art::Cube, "Create a world", Some(play), s * 0.9);
    }
    for (n, (name, line, action, art)) in rows.into_iter().enumerate() {
        let y = b[1] + (44.0 + n as f32 * ROW) * s;
        let row = [b[0] + 6.0 * s, y, b[2] - 6.0 * s, y + (ROW - 4.0) * s];
        let state = canvas.interaction(view, Some(action));
        let lit = state.hovered || state.focused;
        if lit {
            rounded::fill(canvas, row, RADIUS * s * 0.8, GLASS_HOT)?;
            rounded::ring(canvas, row, RADIUS * s * 0.8, 1.2 * s, ACCENT)?;
        }
        // The thumbnail: a rounded tile holding the kind of entry.
        let tile = [row[0] + 6.0 * s, row[1] + 5.0 * s, row[0] + 6.0 * s + (ROW - 14.0) * s, row[3] - 5.0 * s];
        rounded::fill(canvas, tile, 6.0 * s, [30, 28, 52, 230])?;
        rounded::icon(canvas, art, centred(tile, 18.0 * s), if lit { ACCENT } else { TEXT })?;
        let name_style = text(canvas, 13.0, s);
        let line_style = text(canvas, 10.5, s);
        let left = tile[2] + 10.0 * s;
        let room = row[2] - left - 26.0 * s;
        canvas.text_line(&name, [left, row[1] + 6.0 * s], room, name_style, TEXT)?;
        canvas.text_line(&line, [left, row[1] + 23.0 * s], room, line_style, MUTED)?;
        rounded::icon(canvas, Art::ChevronRight, centred([row[2] - 26.0 * s, row[1], row[2] - 8.0 * s, row[3]], 13.0 * s), MUTED)?;
        canvas.hit(action, row)?;
    }
    Ok(())
}

/// The player's character with the account under it, and the social and wardrobe buttons.
fn account(canvas: &mut Canvas<'_>, view: &MenuView, layout: &Layout) -> Result<Option<CharacterPreview>, PaintError> {
    let s = layout.scale;
    let (label, action) = match view.auth_state {
        AuthState::SignedOut | AuthState::Failed(_) => ("Sign in".to_owned(), MenuAction::StartSignIn),
        _ => (view.display_name.clone(), MenuAction::ToggleAccountMenu),
    };
    button(canvas, view, layout.account, Art::User, &label, Some(action), s)?;
    let go = |screen| Some(MenuAction::Navigate(screen));
    button(canvas, view, layout.side[0], Art::Chat, "Social", go(MenuScreen::Friends), s * 0.9)?;
    button(canvas, view, layout.side[1], Art::Paintbrush, "Skins", go(MenuScreen::DressingRoom), s * 0.9)?;
    let stage = layout.character;
    Ok(Some(CharacterPreview { control: stage, clip: stage }))
}

/// The account list under the account button: every saved account with the active one ticked, and a row to add one.
/// A press anywhere else folds it back up.
fn account_menu(canvas: &mut Canvas<'_>, view: &MenuView, layout: &Layout, size: [f32; 2]) -> Result<(), PaintError> {
    let s = layout.scale;
    canvas.pointer_hit(MenuAction::ToggleAccountMenu, [0.0, 0.0, size[0], size[1]])?;
    let anchor = layout.account;
    let rows = view.feeds.accounts.len() + 1;
    let row_h = 38.0 * s;
    let panel = [anchor[0], anchor[3] + 6.0 * s, anchor[2], anchor[3] + 6.0 * s + rows as f32 * row_h + 10.0 * s];
    rounded::fill(canvas, panel, RADIUS * s, [12, 13, 22, 244])?;
    rounded::ring(canvas, panel, RADIUS * s, 1.0 * s, EDGE)?;
    let style = text(canvas, 13.5, s);
    let mut entries: Vec<(String, Art, MenuAction, bool)> = view
        .feeds
        .accounts
        .iter()
        .enumerate()
        .map(|(index, account)| {
            let active = view.feeds.account_active_id.as_deref() == Some(account.id.as_str());
            (account.gamertag.clone(), if active { Art::Tick } else { Art::User }, MenuAction::SwitchAccount(index), active)
        })
        .collect();
    entries.push(("Add account".to_owned(), Art::Plus, MenuAction::AddAccount, false));
    for (n, (label, art, action, active)) in entries.into_iter().enumerate() {
        let y = panel[1] + 5.0 * s + n as f32 * row_h;
        let row = [panel[0] + 5.0 * s, y, panel[2] - 5.0 * s, y + row_h - 2.0 * s];
        let state = canvas.interaction(view, Some(action));
        let lit = state.hovered || state.focused;
        if lit {
            rounded::fill(canvas, row, RADIUS * s * 0.8, GLASS_HOT)?;
        }
        let slot = [row[0] + 8.0 * s, row[1], row[0] + 28.0 * s, row[3]];
        rounded::icon(canvas, art, centred(slot, 16.0 * s), if active || lit { ACCENT } else { MUTED })?;
        canvas.text_line(&label, [row[0] + 36.0 * s, row[1] + 9.0 * s], row[2] - row[0] - 44.0 * s, style, TEXT)?;
        canvas.hit(action, row)?;
    }
    Ok(())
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
            parts.extend(layout.corner);
            parts.extend([layout.logo, layout.api, layout.brand]);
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
        assert!(layout.big[2][3] < layout.small[0][1]);
        assert!(layout.small[0][2] < layout.small[1][0]);
        assert!(layout.logo[3] <= layout.big[0][1], "the logo stays above the first button");
    }

    #[test]
    fn the_corner_squares_stay_apart_and_the_api_square_sits_below_the_column() {
        let layout = Layout::new(1280.0, 720.0, 3.2);
        for pair in layout.corner.windows(2) {
            assert!(pair[0][2] < pair[1][0]);
        }
        assert!(layout.api[1] > layout.small[0][3]);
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
