//! The Vantage title screen: the mod menu's look on the start screen. A column of rounded, see-through buttons under
//! the logo (Singleplayer, Multiplayer, Realms, and a row of Settings and Mods), a Quickplay panel of recent worlds
//! and servers on the left, the player and their account on the right, a row of small square buttons at the top right
//! and the Mod API square at the bottom, over the panorama. Everything it opens is a screen the Java menus draw.

use launcher::menu::{
    MenuAction, MenuScreen, MenuView, auth::AuthState, settings_options::menu_style::MenuStyle, settings_sections::SettingSection,
};
use ui_engine::engine::screen::PaintError;
use vantage_gui::{icon_art::Art, logo};

use crate::{
    CharacterPreview, focus,
    paint::{Bounds, Canvas},
    rounded,
    theme::{BODY, Type},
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
const GLASS_TOP: [u8; 4] = [22, 24, 34, 176];
const GLASS_BOTTOM: [u8; 4] = [14, 15, 22, 70];
/// Under the pointer the glass lifts toward white, as the mod menu's controls do.
const LIFT_TOP: [u8; 4] = [255, 255, 255, 58];
const LIFT_BOTTOM: [u8; 4] = [255, 255, 255, 20];
const EDGE: [u8; 4] = [255, 255, 255, 150];
/// The outline's opacity at the top and the bottom of a control.
const EDGE_FADE: [f32; 2] = [1.0, 0.3];
const EDGE_WIDTH: f32 = 1.7;
/// Every label is white; the line under a Quickplay entry is a little softer.
const TEXT: [u8; 4] = [255, 255, 255, 255];
const MUTED: [u8; 4] = [226, 228, 240, 255];
/// The screen as a whole is drawn this much smaller than its design pixels.
const SHRINK: f32 = 0.84;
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
    /// Where the character shows (it fades out at the bottom) and the larger area it is drawn to fill, so only the
    /// upper body fits.
    character: Bounds,
    character_control: Bounds,
    side: [Bounds; 2],
    /// The square buttons along the top right: menu style, inbox, fullscreen and quit.
    corner: [Bounds; 4],
    /// The Mod API square at the bottom centre.
    api: Bounds,
    /// The small mark at the bottom left, the version beside it and the notice line at the bottom right.
    brand: Bounds,
    /// The left edge of the footer text and the height of its middle, level with the middle of the mark.
    version: [f32; 2],
    sides: bool,
}

impl Layout {
    fn new(width: f32, height: f32, ratio: f32) -> Self {
        let s = (height / 720.0).clamp(0.7, 2.4) * SHRINK;
        let centre = (width / 2.0).round();
        let total = LOGO_HEIGHT + 22.0 + 3.0 * BUTTON + 2.0 * GAP + GAP + BUTTON;
        let top = ((height - total * s) / 2.0 - 8.0 * s).max(8.0 * s).round();
        let logo_h = LOGO_HEIGHT * s;
        // Over the column and narrower than it, as OneClient's mark and name stand over theirs.
        let logo_w = (logo_h * ratio).min(COLUMN * s * 0.72);
        let logo_h = logo_w / ratio;
        let x = centre - COLUMN * s / 2.0;
        let first = top + (LOGO_HEIGHT + 22.0) * s;
        let rect = |x: f32, y: f32, w: f32, h: f32| [x, y, x + w, y + h];
        let big = [0.0, 1.0, 2.0].map(|k| rect(x, first + k * (BUTTON + GAP) * s, COLUMN * s, BUTTON * s));
        let row = first + 3.0 * (BUTTON + GAP) * s;
        let half = (COLUMN - GAP) / 2.0 * s;
        let sides = width >= WIDE * SHRINK * (height / 720.0).clamp(0.7, 2.4).min(1.0);
        let panel = PANEL * s;
        let margin = MARGIN * s;
        let right = width - margin - panel;
        let account = rect(right, first, panel, 44.0 * s);
        let sq = SQUARE * s;
        let edge = EDGE_GAP * s;
        let step = sq + 6.0 * s;
        let corner = [0.0, 1.0, 2.0, 3.0].map(|k| rect(width - edge - sq - (3.0 - k) * step, edge, sq, sq));
        let brand_h = 15.0 * s;
        let brand_w = brand_h * (logo::MARK[2] - logo::MARK[0]) / (logo::MARK[3] - logo::MARK[1]);
        Self {
            scale: s,
            logo: rect(centre - logo_w / 2.0, top + (LOGO_HEIGHT * s - logo_h) / 2.0, logo_w, logo_h),
            big,
            small: [rect(x, row, half, BUTTON * s), rect(x + half + GAP * s, row, half, BUTTON * s)],
            quickplay: rect(margin, first, panel, 44.0 * s + 3.0 * ROW * s + 8.0 * s),
            account,
            // Cut off at the waist, as OneClient shows him: wide enough that a turning head and outstretched arms never
            // touch the edge, and a taller picture behind it so only the upper body shows.
            character: rect(right + panel * 0.5 - 140.0 * s, (account[1] - 210.0 * s).max(0.0), 280.0 * s, 192.0 * s),
            character_control: rect(right + panel * 0.5 - 140.0 * s, (account[1] - 224.0 * s).max(0.0), 280.0 * s, 350.0 * s),
            side: [0.0, 1.0].map(|k| rect(right + k * (panel + GAP * s) / 2.0, first + (44.0 + GAP) * s, (panel - GAP * s) / 2.0, 36.0 * s)),
            corner,
            api: rect(centre - sq * 0.6, height - edge - sq * 1.2, sq * 1.2, sq * 1.2),
            brand: rect(edge, height - edge - brand_h, brand_w, brand_h),
            version: [edge + brand_w + 6.0 * s, height - edge - brand_h / 2.0],
            sides,
        }
    }
}

/// The label style for a text `px` design pixels tall at the layout's scale.
fn text(canvas: &Canvas<'_>, px: f32, scale: f32) -> Type {
    let size = px * scale / canvas.rem.max(f32::EPSILON);
    Type { size, line: size * 1.25, ..BODY }
}

/// The glass and outline of a control: dark glass fading toward transparent with a thick outline fading the same way,
/// lifted toward white under the pointer or with the keyboard focus.
fn plate(canvas: &mut Canvas<'_>, b: Bounds, scale: f32, lit: bool, tint: Option<[u8; 4]>) -> Result<(), PaintError> {
    let radius = RADIUS * scale;
    rounded::fill_fade(canvas, b, radius, GLASS_TOP, GLASS_BOTTOM)?;
    if lit {
        rounded::fill_fade(canvas, b, radius, LIFT_TOP, LIFT_BOTTOM)?;
    }
    let edge = tint.map_or(EDGE, |tint| [tint[0], tint[1], tint[2], if lit { 255 } else { 190 }]);
    let fade = if lit { [1.0, 0.8] } else { EDGE_FADE };
    rounded::ring_fade(canvas, b, radius, EDGE_WIDTH * scale, edge, fade[0], fade[1])
}

/// The square `size` pixels wide centred in `b`.
fn centred(b: Bounds, size: f32) -> Bounds {
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    [cx - size / 2.0, cy - size / 2.0, cx + size / 2.0, cy + size / 2.0]
}

/// A button with its icon and label side by side, together centred. With no action it is dimmed.
fn button(canvas: &mut Canvas<'_>, view: &MenuView, b: Bounds, art: Art, label: &str, action: Option<MenuAction>, scale: f32) -> Result<(), PaintError> {
    let state = canvas.interaction(view, action);
    let lit = action.is_some() && (state.hovered || state.focused);
    plate(canvas, b, scale, lit, None)?;
    let colour = if action.is_some() { TEXT } else { MUTED };
    let size = (b[3] - b[1]) * 0.44;
    let gap = 9.0 * scale;
    let style = text(canvas, 14.5, scale);
    let width = canvas.measure(label, style)?.min((b[2] - b[0]) - size - gap - 16.0 * scale);
    let left = (b[0] + b[2] - (size + gap + width)) / 2.0;
    rounded::icon(canvas, art, centred([left, b[1], left + size, b[3]], size), colour)?;
    canvas.text_centred(label, [left + size + gap, b[1], left + size + gap + width + 1.0, b[3]], style, colour, false)?;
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
    let tint = if danger { DANGER } else { TEXT };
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
    rounded::ring_fade(canvas, tip, 6.0 * scale, EDGE_WIDTH * scale, EDGE, 1.0, 0.4)?;
    canvas.text_centred(label, tip, style, TEXT, false)
}

/// One Quickplay row: its name, the line under it, what starts it and the icon of its kind.
type Recent = (String, String, MenuAction, Art);

/// What Quickplay lists: worlds and servers taken in turn, so the last worlds played and the last servers joined
/// both show.
fn recent(view: &MenuView) -> Vec<Recent> {
    let worlds = view
        .local_worlds
        .iter()
        .enumerate()
        .map(|(index, world)| (world.name.clone(), format!("Singleplayer · {}", world.game_mode), MenuAction::PlayLocalWorld(index), Art::Cube));
    let mut servers: Vec<(usize, &launcher::menu::SavedServer)> = view.servers.iter().enumerate().collect();
    servers.sort_by_key(|(_, server)| std::cmp::Reverse(server.last_joined_unix));
    let servers = servers.into_iter().map(|(index, server)| (server.name.clone(), server.address.clone(), MenuAction::PlaySaved(index), Art::Globe));
    let (mut worlds, mut servers) = (worlds, servers);
    let mut rows = Vec::new();
    while rows.len() < 3 {
        let before = rows.len();
        rows.extend(worlds.next());
        if rows.len() < 3 {
            rows.extend(servers.next());
        }
        if rows.len() == before {
            break;
        }
    }
    rows
}

/// Where the menu-style switch sits, the same top right square on every style's home and pause screens.
pub(crate) fn style_square_bounds(size: [f32; 2]) -> Bounds {
    Layout::new(size[0], size[1], logo::SIZE[0] / logo::SIZE[1]).corner[0]
}

/// The switch's picture, drawn over the button of whichever style is showing: it shows the style the button leads to,
/// the Vantage mark in plain white for Vantage.
pub(crate) fn draw_style_icon(canvas: &mut Canvas<'_>, bounds: Bounds, leads_to: MenuStyle) -> Result<(), PaintError> {
    let inner = centred(bounds, (bounds[2] - bounds[0]) * 0.56);
    match leads_to {
        MenuStyle::Vantage => rounded::mark_flat(canvas, inner, [255, 255, 255, 255]),
        MenuStyle::Java => rounded::icon(canvas, Art::Creeper, inner, TEXT),
        MenuStyle::Bedrock => rounded::icon(canvas, Art::Cube, inner, TEXT),
    }
}

/// Draws the Vantage title and returns where the player's character stands for the adapter to draw.
pub(crate) fn draw(canvas: &mut Canvas<'_>, view: &MenuView, size: [f32; 2]) -> Result<Option<CharacterPreview>, PaintError> {
    let layout = Layout::new(size[0], size[1], logo::SIZE[0] / logo::SIZE[1]);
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
    rounded::logo(canvas, layout.logo, None, Some((2.0 * s, 110)))?;
    let go = |screen: MenuScreen| Some(MenuAction::Navigate(screen));
    let api = MenuAction::OpenSettingsSection(SettingSection::Mods.definition().index);
    for (b, art, label, action) in [
        (layout.big[0], Art::User, "Singleplayer", go(MenuScreen::Play)),
        (layout.big[1], Art::Globe, "Multiplayer", go(MenuScreen::Servers)),
        (layout.big[2], Art::Diamond, "Realms", go(MenuScreen::Social)),
        (layout.small[0], Art::Settings, "Settings", go(MenuScreen::Settings)),
        // The mod menu itself; the cube at the bottom is the list of mod files.
        (layout.small[1], Art::DefaultMod, "Mods", Some(MenuAction::OpenModMenu)),
    ] {
        button(canvas, view, b, art, label, action, s)?;
    }
    let mut character = None;
    if layout.sides {
        quickplay(canvas, view, layout)?;
        character = account(canvas, view, layout)?;
    }
    // The brand at the bottom left, and the notice at the bottom right.
    rounded::logo(canvas, layout.brand, Some(vantage_gui::logo::Part::Mark), None)?;
    // The footer: the name, then the version and the notice, small and translucent, each centred on the mark's middle.
    let name_style = text(canvas, 9.5, s);
    let name = launcher::PRODUCT_NAME.to_uppercase();
    let name_width = canvas.measure(&name, name_style)?;
    let centred_line = |size: f32| layout.version[1] - size * 1.25 * s / 2.0;
    canvas.text_line(&name, [layout.version[0], centred_line(9.5)], name_width + 4.0, name_style, TEXT)?;
    let small = text(canvas, 8.5, s);
    let glass = [255, 255, 255, 150];
    let version_at = [layout.version[0] + name_width + 6.0 * s, centred_line(8.5)];
    canvas.text_line(launcher::PRODUCT_VERSION, version_at, size[0] * 0.2, small, glass)?;
    let notice = "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.";
    let width = canvas.measure(notice, small)?;
    if size[0] >= 1100.0 * s.min(1.0) {
        canvas.text_line(notice, [size[0] - width - EDGE_GAP * s, centred_line(8.5)], width + 4.0, small, glass)?;
    }
    // The square buttons: menu style, inbox, fullscreen and quit, then the Mod API.
    let (index, value) = view.settings_options.menu_style_switch();
    let style_name = format!("Switch to {}", view.settings_options.menu_style().other().label());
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
        // A dot on the inbox square while something waits in it.
        if art == Art::Bell && unread > 0 {
            let dot = 8.0 * s;
            rounded::fill(canvas, [b[2] - dot - 3.0 * s, b[1] + 3.0 * s, b[2] - 3.0 * s, b[1] + 3.0 * s + dot], dot / 2.0, DANGER)?;
        }
    }
    if square(canvas, view, layout.api, Art::Cube, api, s, false)? {
        tips.push((layout.api, "Mod API".to_owned(), true));
    }
    if layout.sides {
        account_menu(canvas, view, layout, size)?;
    }
    for (b, name, above) in tips {
        tooltip(canvas, b, &name, s, above, size[0])?;
    }
    canvas.end_focus_region(screen);
    Ok(character)
}

/// Quickplay: a heading button that folds the recent worlds and servers away and unfolds them again, each of them one
/// press from playing.
fn quickplay(canvas: &mut Canvas<'_>, view: &MenuView, layout: &Layout) -> Result<(), PaintError> {
    let s = layout.scale;
    let b = layout.quickplay;
    let head = [b[0], b[1], b[2], b[1] + 36.0 * s];
    let toggle = MenuAction::ToggleQuickplay;
    let state = canvas.interaction(view, Some(toggle));
    // How far the list is unfolded, easing between 0 (folded) and 1 (open) when the heading is pressed.
    let open = canvas.feedback(state, true, !view.feeds.quickplay_collapsed, crate::motion::Kind::Slide).selected.clamp(0.0, 1.0);
    plate(canvas, head, s, state.hovered || state.focused, None)?;
    let style = text(canvas, 14.0, s);
    let width = canvas.measure("Quickplay", style)?;
    let (icon, gap) = (16.0 * s, 9.0 * s);
    let left = (head[0] + head[2] - (icon + gap + width)) / 2.0;
    rounded::icon(canvas, Art::ArrowIn, centred([left, head[1], left + icon, head[3]], icon), TEXT)?;
    canvas.text_centred("Quickplay", [left + icon + gap, head[1], left + icon + gap + width + 1.0, head[3]], style, TEXT, false)?;
    // The chevron points down while the list is folded and up while it is open, turning as the list moves.
    let turn = std::f32::consts::FRAC_PI_2 * (1.0 - 2.0 * open);
    rounded::icon_turned(canvas, Art::ChevronRight, centred([head[2] - 30.0 * s, head[1], head[2] - 10.0 * s, head[3]], 13.0 * s), TEXT, turn)?;
    canvas.hit(toggle, head)?;
    if open <= 0.005 {
        return Ok(());
    }
    // The rows slide down out of the heading as the list opens and back up into it as it shuts: a window as wide as the
    // list and as tall as the unfolded part reveals them, and they travel behind its top edge.
    let list = 3.0 * ROW * s;
    let window = [b[0] - 3.0 * s, head[3] + 2.0 * s, b[2] + 3.0 * s, head[3] + 2.0 * s + (list + 6.0 * s) * open];
    let slide = -(1.0 - open) * (list + 10.0 * s);
    let faded = canvas.alpha;
    canvas.alpha *= (open * 1.6).min(1.0);
    let scope = canvas.begin_clip(window)?;
    let result = quickplay_rows(canvas, view, layout, slide, open > 0.6);
    canvas.end_clip(scope);
    canvas.alpha = faded;
    result
}

/// The Quickplay rows, shifted down by `slide` pixels; they take presses only while `live`.
fn quickplay_rows(canvas: &mut Canvas<'_>, view: &MenuView, layout: &Layout, slide: f32, live: bool) -> Result<(), PaintError> {
    let s = layout.scale;
    let b = layout.quickplay;
    let rows = recent(view);
    if rows.is_empty() {
        let row = [b[0], b[1] + 44.0 * s + slide, b[2], b[1] + (44.0 + ROW - 6.0) * s + slide];
        return button(canvas, view, row, Art::Cube, "Create a world", live.then_some(MenuAction::Navigate(MenuScreen::Play)), s * 0.9);
    }
    for (n, (name, line, action, art)) in rows.into_iter().enumerate() {
        let y = b[1] + (44.0 + n as f32 * ROW) * s + slide;
        let row = [b[0], y, b[2], y + (ROW - 6.0) * s];
        let state = canvas.interaction(view, Some(action));
        plate(canvas, row, s, live && (state.hovered || state.focused), None)?;
        // The thumbnail: a rounded tile holding the kind of entry.
        let tile = [row[0] + 6.0 * s, row[1] + 6.0 * s, row[0] + 6.0 * s + (ROW - 18.0) * s, row[3] - 6.0 * s];
        rounded::fill(canvas, tile, 5.0 * s, [255, 255, 255, 26])?;
        rounded::icon(canvas, art, centred(tile, 17.0 * s), TEXT)?;
        let name_style = text(canvas, 13.0, s);
        let line_style = text(canvas, 10.5, s);
        let left = tile[2] + 10.0 * s;
        let room = row[2] - left - 26.0 * s;
        canvas.text_line(&name, [left, row[1] + 6.0 * s], room, name_style, TEXT)?;
        canvas.text_line(&line, [left, row[1] + 22.0 * s], room, line_style, MUTED)?;
        rounded::icon(canvas, Art::ChevronRight, centred([row[2] - 26.0 * s, row[1], row[2] - 8.0 * s, row[3]], 13.0 * s), MUTED)?;
        if live {
            canvas.hit(action, row)?;
        }
    }
    Ok(())
}

/// The name on the account button: the active saved account's gamertag (the one ticked in its list), else the profile's
/// or the display name.
fn account_name(view: &MenuView) -> String {
    view.feeds
        .accounts
        .iter()
        .find(|account| view.feeds.account_active_id.as_deref() == Some(account.id.as_str()) && !account.gamertag.is_empty())
        .map_or_else(|| launcher::menu::profile::current_name(view).to_owned(), |account| account.gamertag.clone())
}

/// The player's character with the account under it, and the social and wardrobe buttons.
fn account(canvas: &mut Canvas<'_>, view: &MenuView, layout: &Layout) -> Result<Option<CharacterPreview>, PaintError> {
    let s = layout.scale;
    let (label, action) = match view.auth_state {
        AuthState::SignedOut | AuthState::Failed(_) => ("Sign in".to_owned(), MenuAction::StartSignIn),
        _ => (account_name(view), MenuAction::ToggleAccountMenu),
    };
    button(canvas, view, layout.account, Art::User, &label, Some(action), s)?;
    if action == MenuAction::ToggleAccountMenu {
        let b = layout.account;
        // The same easing the list slides with, so the arrow turns as it opens and shuts.
        let state = canvas.interaction(view, Some(action));
        let open = canvas.feedback(state, true, view.feeds.account_menu_open, crate::motion::Kind::Slide).selected.clamp(0.0, 1.0);
        let turn = std::f32::consts::FRAC_PI_2 * (1.0 - 2.0 * open);
        rounded::icon_turned(canvas, Art::ChevronRight, centred([b[2] - 30.0 * s, b[1], b[2] - 10.0 * s, b[3]], 13.0 * s), TEXT, turn)?;
    }
    let go = |screen| Some(MenuAction::Navigate(screen));
    button(canvas, view, layout.side[0], Art::Chat, "Social", go(MenuScreen::Friends), s * 0.9)?;
    button(canvas, view, layout.side[1], Art::Paintbrush, "Skins", go(MenuScreen::DressingRoom), s * 0.9)?;
    let stage = layout.character;
    Ok(Some(CharacterPreview { control: layout.character_control, clip: stage }))
}

/// The account list under the account button: every saved account with the active one ticked, and a row to add one. It
/// slides down out of the button and back up into it, and a press anywhere else folds it back up.
fn account_menu(canvas: &mut Canvas<'_>, view: &MenuView, layout: &Layout, size: [f32; 2]) -> Result<(), PaintError> {
    let s = layout.scale;
    let toggle = MenuAction::ToggleAccountMenu;
    let state = canvas.interaction(view, Some(toggle));
    let wanted = view.feeds.account_menu_open;
    let open = canvas.feedback(state, true, wanted, crate::motion::Kind::Slide).selected.clamp(0.0, 1.0);
    if open <= 0.005 {
        return Ok(());
    }
    if wanted {
        canvas.pointer_hit(toggle, [0.0, 0.0, size[0], size[1]])?;
    }
    let anchor = layout.account;
    let rows = view.feeds.accounts.len() + 1;
    let row_h = 38.0 * s;
    let height = rows as f32 * row_h + 10.0 * s;
    let top = anchor[3] + 6.0 * s;
    let panel = [anchor[0], top, anchor[2], top + height];
    // The list travels down out of the button's lower edge, which is where it is cut: it comes from behind the button
    // and goes back behind it, with nothing cut anywhere else.
    let window = [panel[0] - 8.0 * s, anchor[3] - 1.0 * s, panel[2] + 8.0 * s, top + height + 12.0 * s];
    let slide = -(1.0 - open) * (height + 6.0 * s + 6.0 * s);
    let faded = canvas.alpha;
    canvas.alpha *= (open * 1.6).min(1.0);
    let scope = canvas.begin_clip(window)?;
    let result = account_rows(canvas, view, panel, slide, row_h, wanted && open > 0.6);
    canvas.end_clip(scope);
    canvas.alpha = faded;
    result
}

/// The account list's panel and rows, shifted down by `slide` pixels; they take presses only while `live`.
fn account_rows(canvas: &mut Canvas<'_>, view: &MenuView, panel: Bounds, slide: f32, row_h: f32, live: bool) -> Result<(), PaintError> {
    let s = row_h / 38.0;
    let panel = [panel[0], panel[1] + slide, panel[2], panel[3] + slide];
    // Transparent black, as the mod menu's panels are: dark glass that lets the blurred background through.
    rounded::fill_fade(canvas, panel, RADIUS * s, [8, 8, 12, 232], [8, 8, 12, 208])?;
    rounded::ring_fade(canvas, panel, RADIUS * s, EDGE_WIDTH * s, EDGE, 1.0, 0.4)?;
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
        let lit = live && (state.hovered || state.focused);
        if lit {
            rounded::fill_fade(canvas, row, RADIUS * s * 0.8, LIFT_TOP, LIFT_BOTTOM)?;
        }
        let slot = [row[0] + 8.0 * s, row[1], row[0] + 28.0 * s, row[3]];
        rounded::icon(canvas, art, centred(slot, 16.0 * s), if active || lit { TEXT } else { MUTED })?;
        canvas.text_line(&label, [row[0] + 36.0 * s, row[1] + 9.0 * s], row[2] - row[0] - 44.0 * s, style, TEXT)?;
        if live {
            canvas.hit(action, row)?;
        }
    }
    Ok(())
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
