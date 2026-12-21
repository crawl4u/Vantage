//! The Vantage menu on the GUI toolkit (`vantage-gui`): the Mods page and the settings pages are scenes built
//! here each frame from the settings, with hover, press, drag, scrolling and clicks handled from raw pointer
//! input, and the scene is handed to the host's painter. Clicks become the same events the JSON menu's controls
//! sent, so the settings logic is shared.

use std::collections::HashMap;

use vantage_gui::icon_art::Art;
use vantage_gui::icons::{GRID, Glyph};
use vantage_gui::{
    anim::Spring,
    geom::{Rect, Vec2},
    layout,
    scene::{Align, Primitive, Scene},
    style::{Border, Color, Fill, Radii},
};
use vantage_ui::{
    options::{Kind, Opt},
    shell::{SIDEBAR_WIDTH, window_px},
    tokens::{Palette, RADII, Rgba, px, space, text},
};

use crate::config::Settings;
use crate::menu_v2;
use crate::panel::PanelState;

/// The face the menu's text uses.
mod editor;
pub use editor::{EditorContext, GRID_STEP};
mod previews;

const FONT: &str = "mod_panel_display";
/// Cards per row, as the JSON Mods page has them.
const COLUMNS: usize = 4;

/// The search pill, relative to the window's top left.
#[must_use]
pub fn search_rect() -> Rect {
    let [w, _] = window_px();
    let close = Rect::new(w - px(space::XXL + 28.0), px(space::XL), px(28.0), px(28.0));
    let width = px(200.0);
    Rect::new(close.x - px(space::M) - width, close.y, width, close.h)
}

/// The text keys pressed this frame, as characters (a few per frame is all a person can type).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Typed {
    pub chars: [char; 8],
    pub len: u8,
    pub backspaces: u8,
    pub submit: bool,
    pub cancel: bool,
}

/// The character a physical key types on a US keyboard, with Shift held or not.
fn key_char(key: &str, shift: bool) -> Option<char> {
    let pick = |plain: char, shifted: char| Some(if shift { shifted } else { plain });
    if let Some(letter) = key.strip_prefix("Key").filter(|k| k.len() == 1) {
        let c = letter.chars().next()?.to_ascii_lowercase();
        return Some(if shift { c.to_ascii_uppercase() } else { c });
    }
    if let Some(d) = key.strip_prefix("Digit").or_else(|| key.strip_prefix("Numpad")).filter(|k| k.len() == 1) {
        let c = d.chars().next()?;
        if c.is_ascii_digit() {
            return if key.starts_with("Digit") {
                match c {
                    '1' => pick('1', '!'),
                    '2' => pick('2', '@'),
                    '3' => pick('3', '#'),
                    '4' => pick('4', '$'),
                    '5' => pick('5', '%'),
                    '6' => pick('6', '^'),
                    '7' => pick('7', '&'),
                    '8' => pick('8', '*'),
                    '9' => pick('9', '('),
                    _ => pick('0', ')'),
                }
            } else {
                Some(c)
            };
        }
    }
    match key {
        "Space" => Some(' '),
        "Minus" => pick('-', '_'),
        "Equal" => pick('=', '+'),
        "Period" | "NumpadDecimal" => pick('.', '>'),
        "Comma" => pick(',', '<'),
        "Slash" => pick('/', '?'),
        "Semicolon" => pick(';', ':'),
        "Quote" => pick('\'', '"'),
        "BracketLeft" => pick('[', '{'),
        "BracketRight" => pick(']', '}'),
        "Backslash" => pick('\\', '|'),
        "Backquote" => pick('`', '~'),
        _ => None,
    }
}

/// The keys that type text, which the host only reports to the menu while it has reserved them.
#[must_use]
pub fn text_keys() -> Vec<String> {
    let mut keys: Vec<String> = ('A'..='Z').map(|c| format!("Key{c}")).collect();
    keys.extend((0..=9).map(|d| format!("Digit{d}")));
    keys.extend(["Space", "Minus", "Equal", "Period", "Comma", "Slash", "Semicolon", "Quote", "BracketLeft", "BracketRight", "Backslash", "Backquote", "NumpadDecimal"].map(str::to_owned));
    keys.extend(["Backspace", "Enter", "NumpadEnter", "Escape", "ShiftLeft", "ShiftRight"].map(str::to_owned));
    keys
}

/// What this frame's key presses type.
#[must_use]
pub fn typed_from_keys(keys: &[String], shift: bool) -> Typed {
    let mut out = Typed::default();
    for key in keys {
        match key.as_str() {
            "Backspace" => out.backspaces = out.backspaces.saturating_add(1),
            "Enter" | "NumpadEnter" => out.submit = true,
            "Escape" => out.cancel = true,
            other => {
                if let Some(c) = key_char(other, shift) {
                    if usize::from(out.len) < out.chars.len() {
                        out.chars[usize::from(out.len)] = c;
                        out.len += 1;
                    }
                }
            }
        }
    }
    out
}

/// What the pointer did this frame, in the scene's units (the viewport's top left is the origin).
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// The keys typed this frame.
    pub typed: Typed,
    pub pointer: Option<Vec2>,
    /// The primary button went down this frame.
    pub pressed: bool,
    /// The primary button is down.
    pub held: bool,
    /// The wheel's movement this frame, positive scrolling up.
    pub wheel: f32,
    /// Seconds since the last frame.
    pub dt: f32,
    /// The viewport's size.
    pub viewport: [f32; 2],
    /// Enter or Escape was pressed, which ends editing the search text.
    pub dismiss: bool,
    /// The secondary button went down this frame.
    pub secondary: bool,
    /// Alt is held.
    pub alt: bool,
}

/// Something the page wants done.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// An event for the settings logic, by the id the JSON menu's control had.
    Event(String),
    /// An event with a value (a switch's new state, a slider's value).
    EventValue(String, f32),
    /// The text of a field, as typed so far (`submit` when Enter ended the edit).
    Text { id: String, text: String, submit: bool },
    Close,
}

/// The most characters typed into one field of the menu.
const MAX_FIELD_CHARS: usize = 256;

/// How far right of the favourite star the hide button sits on a card, so the two never touch, in design units.
const HIDE_OFFSET: f32 = 30.0;

/// How much of a card a preview leaves free at its sides and its top, for the buttons in the corners, in design units.
const PREVIEW_SIDE: f32 = 12.0;
const PREVIEW_TOP: f32 = 22.0;
const PREVIEW_KEYS_TOP: f32 = 6.0;

/// A mod card's corner radius, in design units.
const CARD_RADIUS: f32 = 12.0;

/// The window's corner radius, in design units.
const WINDOW_RADIUS: f32 = 14.0;

/// What a region of the page is, packed into the scene's region ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Card(usize),
    Switch(usize),
    Star(usize),
    Hide(usize),
    Chip(usize),
    Sort(usize),
    Nav(usize),
    Close,
    Back,
    /// A control of a settings page, by its place in this frame's list.
    Act(usize),
    /// The notifications bell at the foot of the sidebar.
    Bell,
}

impl Hit {
    fn id(self) -> u64 {
        let (kind, n) = match self {
            Hit::Card(n) => (1, n),
            Hit::Switch(n) => (2, n),
            Hit::Star(n) => (3, n),
            Hit::Hide(n) => (4, n),
            Hit::Chip(n) => (5, n),
            Hit::Sort(n) => (6, n),
            Hit::Nav(n) => (7, n),
            Hit::Close => (8, 0),
            Hit::Back => (9, 0),
            Hit::Act(n) => (10, n),
            Hit::Bell => (11, 0),
        };
        (kind << 32) | n as u64
    }

    fn from_id(id: u64) -> Option<Hit> {
        let n = (id & 0xFFFF_FFFF) as usize;
        Some(match id >> 32 {
            1 => Hit::Card(n),
            2 => Hit::Switch(n),
            3 => Hit::Star(n),
            4 => Hit::Hide(n),
            5 => Hit::Chip(n),
            6 => Hit::Sort(n),
            7 => Hit::Nav(n),
            8 => Hit::Close,
            9 => Hit::Back,
            10 => Hit::Act(n),
            11 => Hit::Bell,
            _ => return None,
        })
    }
}

/// What a control of a settings page does when used.
#[derive(Clone, Debug)]
enum Act {
    /// Flips a switch: the event carries the new state.
    Toggle { id: String, on: bool },
    /// A press that sends an event.
    Press(String),
    /// A slider: pressing it starts a drag along `track`.
    Slider { id: String, track: Rect, min: f32, max: f32, step: f32 },
    /// A text field: pressing it starts typing into it.
    Field { id: String, text: String },
    /// The three dots of a row: opens its menu.
    RowMenu(RowMenu),
    /// Anything outside the open row menu: closes it.
    Dismiss,
    /// The dots of a profile card: opens its menu.
    CardMenu(CardMenu),
    /// A square dragged in both ways: `across` takes the position along it from 0 to 1, `down` the position down it.
    Square { across: String, down: String, area: Rect },
}

/// A profile card's menu: whose it is and where it opens.
#[derive(Clone, Debug, PartialEq)]
struct CardMenu {
    slot: usize,
    name: String,
    starred: bool,
    at: Vec2,
}

/// The icons a profile can wear, in the order the Change icon item steps through them.
const PROFILE_ICONS: [Art; 10] = [Art::Profiles, Art::Star, Art::Settings, Art::Cog, Art::Paintbrush, Art::Keyboard, Art::Hud, Art::Combat, Art::Qol, Art::Cloud];
const _: () = assert!(PROFILE_ICONS.len() == crate::menu_prefs::PROFILE_ICONS);

/// A row's menu of actions: where it opens and what its row allows.
#[derive(Clone, Debug, PartialEq)]
struct RowMenu {
    /// The row's control id.
    id: String,
    /// The row holds a key, which the menu can unbind.
    key: bool,
    /// The row differs from its default, which the menu can restore.
    changed: bool,
    /// The menu's corner, in window units.
    at: Vec2,
}

fn color(c: Rgba) -> Color {
    Color::rgba(c[0], c[1], c[2], c[3])
}

/// Draws into a scene at the window's place in the viewport, in the window's own units.
struct Painter {
    scene: Scene,
    origin: Vec2,
    p: Palette,
    hover: Option<Hit>,
    /// How far each recently hovered region is lit, easing in and out.
    lit_amounts: Vec<(Hit, f32)>,
    /// The window's size while it opens, as a fraction of its size once open: everything is drawn about its centre.
    zoom: f32,
    /// The light theme is on: lines and veils that are white on the dark theme are black on it.
    light: bool,
}

impl Painter {
    /// A faint line or veil of the theme's ink at `alpha`: white on the dark theme, black on the light one.
    fn veil(&self, alpha: f32) -> Rgba {
        if self.light { [0.0, 0.0, 0.0, alpha] } else { [1.0, 1.0, 1.0, alpha] }
    }

    /// How lit region `h` is, from 0 (untouched) to 1 (under the pointer).
    fn amount(&self, h: Hit) -> f32 {
        self.lit_amounts.iter().find(|(k, _)| *k == h).map_or(0.0, |(_, v)| *v)
    }

    /// `base` eased toward `hot` as the pointer arrives over `h`.
    fn hot(&self, h: Hit, base: Rgba, hot: Rgba) -> Rgba {
        let t = self.amount(h);
        std::array::from_fn(|i| base[i] + (hot[i] - base[i]) * t)
    }

    fn at(&self, r: Rect) -> Rect {
        let [w, h] = window_px();
        let (cx, cy) = (w / 2.0, h / 2.0);
        let z = self.zoom;
        Rect::new(self.origin.x + cx + (r.x - cx) * z, self.origin.y + cy + (r.y - cy) * z, r.w * z, r.h * z)
    }

    fn lit(&self, h: Hit) -> bool {
        self.hover == Some(h)
    }

    /// A thin scroll bar down the right of a scrolling area, shown only when there is more than fits: the thumb's size is
    /// the share of the content in view and its place is how far the content has scrolled.
    fn scrollbar(&mut self, view: Rect, content: f32, scroll: f32) -> Option<(Rect, Rect)> {
        if content <= view.h + 1.0 {
            return None;
        }
        let track = Rect::new(view.right() + px(7.0), view.y, px(3.0), view.h);
        self.rect(track, self.veil(0.07), Radii::all(track.w / 2.0));
        let thumb_h = (view.h * view.h / content).max(px(24.0)).min(view.h);
        let t = (scroll / (content - view.h)).clamp(0.0, 1.0);
        let thumb = Rect::new(track.x, track.y + (view.h - thumb_h) * t, track.w, thumb_h);
        self.rect(thumb, self.veil(0.35), Radii::all(track.w / 2.0));
        Some((self.at(track), self.at(thumb)))
    }

    /// The crosshair's shapes, laid out in design units from `(x, y)` and drawn `k` times their size.
    fn preview_shapes(&mut self, x: f32, y: f32, k: f32, shapes: &[crate::menu_v2::PreviewShape]) {
        for shape in shapes {
            match *shape {
                crate::menu_v2::PreviewShape::Bar { rect, radius, color } => {
                    self.rect(Rect::new(x + px(rect[0]) * k, y + px(rect[1]) * k, px(rect[2]) * k, px(rect[3]) * k), color, Radii::all(px(radius) * k));
                }
                crate::menu_v2::PreviewShape::Ring { centre, outer, inner, color } => {
                    let r = Rect::new(x + px(centre[0] - outer) * k, y + px(centre[1] - outer) * k, px(outer * 2.0) * k, px(outer * 2.0) * k);
                    if inner <= 0.0 {
                        self.rect(r, color, Radii::all(px(outer) * k));
                    } else {
                        self.ring(r, Radii::all(px(outer) * k), px(outer - inner) * k, color);
                    }
                }
            }
        }
    }

    /// An icon centred in `r`, `size` across, in colour `c`.
    fn glyph(&mut self, r: Rect, icon: impl Into<Glyph>, size: f32, c: Rgba) {
        let box_ = self.at(Rect::new(r.x + (r.w - size) / 2.0, r.y + (r.h - size) / 2.0, size, size));
        match icon.into() {
            Glyph::Font(glyph) => {
                // The font's glyphs sit right of their cell's centre, so the square moves left to put them on the art's centre line.
                let square = Rect::new(r.x + (r.w - size) / 2.0 - size * 0.27, r.y + (r.h - size) / 2.0, size, size);
                self.icon(square, glyph, size * 1.1, c);
            }
            Glyph::Line(name) => {
                if let Some(contours) = vantage_gui::icon_custom::strokes(name) {
                    self.scene.push(Primitive::Line { rect: box_, view: [GRID, GRID], contours, color: color(c), width: vantage_gui::icon_custom::STROKE });
                }
            }
            Glyph::Pixel(art) => {
                // Each lit run is a one-pixel-high rectangle; all of them go in one hard-edged fill so the
                // pixels stay square and no seams show between neighbours.
                let rects: Vec<Vec<[f32; 2]>> = art
                    .runs
                    .iter()
                    .map(|[x, y, w]| {
                        let (x0, y0, x1, y1) = (f32::from(*x), f32::from(*y), f32::from(*x) + f32::from(*w), f32::from(*y) + 1.0);
                        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
                    })
                    .collect();
                let side = f32::from(art.size);
                self.scene.push(Primitive::Pixels { rect: box_, view: [side, side], contours: rects, color: color(c) });
            }
            Glyph::Layered(art) => {
                // Faintest layer first, each at its own share of the colour's opacity.
                for (alpha, shapes) in art.layers {
                    let faint = [c[0], c[1], c[2], c[3] * f32::from(*alpha) / 255.0];
                    for shape in *shapes {
                        let rings: Vec<Vec<[f32; 2]>> = shape.iter().map(|ring| ring.to_vec()).collect();
                        self.scene.push(Primitive::Path { rect: box_, view: [GRID, GRID], contours: rings, color: color(faint), stroke: None });
                    }
                }
            }
            Glyph::Art(art) => {
                for shape in art.shapes() {
                    let rings: Vec<Vec<[f32; 2]>> = shape.iter().map(|ring| ring.to_vec()).collect();
                    self.scene.push(Primitive::Path { rect: box_, view: [GRID, GRID], contours: rings, color: color(c), stroke: None });
                }
            }
        }
    }

    fn rect(&mut self, r: Rect, fill: Rgba, radii: Radii) {
        let rect = self.at(r);
        self.scene.push(Primitive::Rect { rect, fill: Fill::Solid(color(fill)), radii, border: None, shadow: None });
    }

    fn ring(&mut self, r: Rect, radii: Radii, width: f32, c: Rgba) {
        let rect = self.at(r);
        self.scene.push(Primitive::Rect { rect, fill: Fill::None, radii, border: Some(Border { width, color: color(c) }), shadow: None });
    }

    fn text(&mut self, r: Rect, s: &str, size: f32, c: Rgba, align: Align) {
        let rect = self.at(r);
        self.scene.push(Primitive::Text { rect, text: s.to_owned(), size: size * self.zoom, color: color(c), align, font: FONT });
    }

    /// Text in a named font; `"default"` is the game's own font, so it follows the player's texture pack.
    fn text_in(&mut self, r: Rect, s: &str, size: f32, c: Rgba, align: Align, font: &'static str) {
        let rect = self.at(r);
        self.scene.push(Primitive::Text { rect, text: s.to_owned(), size: size * self.zoom, color: color(c), align, font });
    }

    /// A line of text vertically centred in a box.
    fn line(&mut self, r: Rect, s: &str, size: f32, c: Rgba, align: Align) {
        let h = size * 1.5;
        // The face sits a little high in its line box, so the box drops by that much to centre the letters.
        self.text(Rect::new(r.x, r.y + (r.h - h) / 2.0 + size * 0.12, r.w, h), s, size, c, align);
    }

    fn icon(&mut self, r: Rect, glyph: &str, size: f32, c: Rgba) {
        let rect = self.at(r);
        if let Some(g) = glyph.chars().next() {
            self.scene.push(Primitive::Icon { rect, glyph: g, size: size * self.zoom, color: color(c) });
        }
    }

    fn region(&mut self, h: Hit, r: Rect) {
        let rect = self.at(r);
        self.scene.region(h.id(), rect);
    }
}

/// The page's state between frames.
pub struct GuiMenu {
    /// The Profiles page's tab (0 all, 1 favorites), the profile being renamed and the open card menu.
    prof_tab: usize,
    renaming: Option<usize>,
    card_menu: Option<CardMenu>,
    /// How far open each section of the page is, from 0 (shut) to 1, by page and section.
    sections: Vec<(String, Spring)>,
    /// How far each overlay has come in, from 0 to 1: the colour picker, a choice's list and a row's menu.
    pop: [Spring; 3],
    /// A square being dragged: the ids its two values go to, its area, and the values last sent.
    square: Option<(String, String, Rect, [f32; 2])>,
    /// The player's menu preferences, as of the frame being built.
    prefs: crate::menu_prefs::MenuPrefs,
    /// The menu of actions a row has open, if any.
    row_menu: Option<RowMenu>,
    /// The rows drawn this frame with what their menu offers, for a right click on one.
    rows: Vec<RowMenu>,
    /// The rect of each row in `rows`.
    row_rects: Vec<Rect>,
    /// The pointer in window units as of this frame's build.
    pointer_local: Option<Vec2>,
    /// The control whose key is being bound, which shows its prompt.
    binding: Option<&'static str>,
    scroll: Spring,
    scroll_target: f32,
    /// The scroll bar's track and thumb on screen as last drawn, and where in the thumb a drag holds it.
    bar: Option<(Rect, Rect)>,
    bar_grab: Option<f32>,
    /// The filter, sort and search the grid was last laid out for: a change takes the page back to the top.
    grid_key: (usize, usize, String),
    hover: Option<Hit>,
    /// Hover easing for every region the pointer has lately been over.
    hot: Vec<(Hit, Spring)>,
    /// How far the page change has run (0 just changed, 1 settled), for the cross-fade.
    page: Spring,
    /// The previous frame scene and where its page content starts, kept for the cross-fade.
    last: Option<(Scene, usize)>,
    /// The scene the old page is fading out from, and where its page content starts.
    outgoing: Option<(Scene, usize)>,
    /// Where the page content starts in the scene being built (after the window and sidebar).
    chrome: usize,
    /// Seconds the pointer has stayed over the same region, for tooltips.
    hover_clock: f32,
    hover_seen: Option<Hit>,
    /// The sort switch highlight position (0 custom order, 1 A to Z).
    sort_slide: Spring,
    /// The page of the sidebar the toolkit draws itself that is open, if one is.
    virt: Option<usize>,
    /// The option a search jumped to, by id, and how long ago: its row is scrolled into view and glows for a moment.
    jump: Option<(String, f32)>,
    /// Whether the page has been scrolled to the jumped option yet.
    jump_scrolled: bool,
    /// The menu was asked to close and is animating out; the host closes it once it has.
    closing: bool,
    /// Whether the notifications popover is open, and how far it has opened.
    notes_open: bool,
    notes: Spring,
    /// The bell in the sidebar footer.
    bell: Rect,
    pressed: Option<Hit>,
    /// What the button went down on this frame, kept even when it came up in the same frame (a quick click).
    down: Option<Hit>,
    /// How lit each card is (0 to 1), easing with the pointer.
    glow: Vec<Spring>,
    /// The scene's content height last frame, for the scroll limit.
    content: f32,
    view: f32,
    /// The search text is being edited: the host's editor draws it, so the page does not.
    searching: bool,
    /// The tab drawn last frame, so the scroll starts over on a new page.
    tab: usize,
    /// The controls of the settings page drawn this frame.
    acts: Vec<Act>,
    /// A slider being dragged: its id, its track and range, and the last value sent.
    drag: Option<(String, Rect, f32, f32, f32, f32)>,
    /// Each switch's knob position (0 off, 1 on), by control id.
    knobs: HashMap<String, Spring>,
    /// The HUD editor's panels and the rectangles of its chrome.
    editor: editor::EditorState,
    /// A card being dragged to a new place in the grid.
    card_drag: Option<CardDrag>,
    /// Where each card is drawn, easing toward its cell (so the grid re-flows smoothly), by card index.
    card_pos: Vec<[Spring; 2]>,
    placed: Vec<bool>,
    /// The grid's cells and area as last drawn, in window units, for dropping a card on one.
    cells: Vec<Rect>,
    grid_view: Rect,
    /// A press on a card turned into a drag, so its release is not a click.
    dragged: bool,
    /// How open the menu is (0 just opened, 1 settled), for its fade and slide in.
    open: Spring,
    /// The text field being typed into: its id and its text so far.
    field: Option<(String, String)>,
    /// Seconds the menu has been open, for the caret's blink.
    clock: f32,
}

/// A press on a card that may become a drag.
#[derive(Clone, Copy, Debug)]
struct CardDrag {
    /// The card's index among all cards, and its place in the grid when the press began.
    card: usize,
    from: usize,
    /// The pointer when it began, and where it grabbed the card (from the card's top left).
    start: Vec2,
    grab: Vec2,
    lifted: bool,
    /// The place the card would take if dropped now.
    target: usize,
}

/// How far the pointer travels before a press on a card becomes a drag, in window units.
const DRAG_START: f32 = 6.0;

impl Default for GuiMenu {
    fn default() -> Self {
        Self {
            prof_tab: 0,
            renaming: None,
            card_menu: None,
            sections: Vec::new(),
            pop: std::array::from_fn(|_| Spring::new(0.0, 24.0)),
            square: None,
            prefs: crate::menu_prefs::MenuPrefs::default(),
            row_menu: None,
            rows: Vec::new(),
            row_rects: Vec::new(),
            pointer_local: None,
            binding: None,
            scroll: Spring::new(0.0, 22.0),
            scroll_target: 0.0,
            bar: None,
            bar_grab: None,
            grid_key: (usize::MAX, usize::MAX, String::new()),
            hover: None,
            hot: Vec::new(),
            page: Spring::new(1.0, 14.0),
            last: None,
            outgoing: None,
            chrome: 0,
            hover_clock: 0.0,
            hover_seen: None,
            sort_slide: Spring::new(0.0, 22.0),
            virt: None,
            jump: None,
            jump_scrolled: false,
            closing: false,
            notes_open: false,
            notes: Spring::new(0.0, 22.0),
            bell: Rect::default(),
            pressed: None,
            down: None,
            glow: Vec::new(),
            content: 0.0,
            view: 0.0,
            searching: false,
            tab: usize::MAX,
            acts: Vec::new(),
            drag: None,
            knobs: HashMap::new(),
            editor: editor::EditorState::default(),
            card_drag: None,
            card_pos: Vec::new(),
            placed: Vec::new(),
            cells: Vec::new(),
            grid_view: Rect::default(),
            dragged: false,
            open: Spring::new(0.0, 30.0),
            field: None,
            clock: 0.0,
        }
    }
}

/// The card under the pointer, by its index in the card list: a hit names the card's place in the shown order, which a
/// filter, a sort or a move makes different from its index.
fn hovered_card(hover: Option<Hit>, order: &[usize]) -> Option<usize> {
    match hover {
        Some(Hit::Card(n) | Hit::Switch(n) | Hit::Star(n) | Hit::Hide(n)) => order.get(n).copied(),
        _ => None,
    }
}

/// Where the window sits in a viewport of `viewport`, centred.
fn window_origin(viewport: [f32; 2]) -> Vec2 {
    let [w, h] = window_px();
    Vec2::new(((viewport[0] - w) / 2.0).max(0.0), ((viewport[1] - h) / 2.0).max(0.0))
}

/// A number as a slider shows it: with as many decimals as its step has.
fn number(v: f32, step: f32) -> String {
    let decimals = if step >= 1.0 || step <= 0.0 { 0 } else { (-step.log10()).ceil().clamp(0.0, 3.0) as usize };
    format!("{v:.decimals$}")
}

/// The width of a title in ems, counted letter by letter: narrow letters, wide ones and capitals take their own share, so the
/// text that follows the title keeps a gap after "Combo counter" as well as after "Fog".
fn title_em(text: &str) -> f32 {
    text.chars()
        .map(|c| match c {
            'i' | 'l' | 'j' | 't' | 'f' | 'r' | 'I' | ' ' | '.' | ',' | ':' | '\'' | '!' | '|' => 0.34,
            'm' | 'w' | 'M' | 'W' => 0.95,
            c if c.is_uppercase() => 0.78,
            _ => 0.63,
        })
        .sum()
}

/// How long the option a search jumped to glows, in seconds.
const JUMP_SECONDS: f32 = 2.6;

/// The id prefix of the field that types a slider's number: the rest is the slider's own id.
const NUM_PREFIX: &str = "num:";

/// The action for text typed into field `id`: a slider's number becomes its value, anything else is a text.
fn text_action(id: String, text: String, submit: bool) -> Option<Action> {
    match id.strip_prefix(NUM_PREFIX) {
        Some(slider) => {
            if !submit {
                return None;
            }
            text.trim().replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| Action::EventValue(slider.to_owned(), v))
        }
        None => Some(Action::Text { id, text, submit }),
    }
}

/// A lighter version of a colour, for a hovered accent button.
fn color_up(c: Rgba) -> Rgba {
    [(c[0] + 0.12).min(1.0), (c[1] + 0.12).min(1.0), (c[2] + 0.12).min(1.0), c[3]]
}

/// The value a pointer at `x` picks along a slider's track, snapped to its step.
fn slider_value(x: f32, track: Rect, min: f32, max: f32, step: f32) -> f32 {
    let t = ((x - track.x) / track.w).clamp(0.0, 1.0);
    let raw = min + t * (max - min);
    if step > 0.0 { (min + ((raw - min) / step).round() * step).clamp(min, max) } else { raw }
}

impl GuiMenu {
    /// Moves the scroll for the wheel and this frame's time, over content of the last frame's size.
    /// The menu was closed: it fades in again the next time it opens.
    pub fn closed(&mut self) {
        self.open.snap(0.0);
        self.searching = false;
        self.card_drag = None;
        self.drag = None;
        self.field = None;
        self.last = None;
        self.outgoing = None;
        // The page that was open stays selected: the toolkit's own pages (Keybinds, Themes ...) share the General tab's
        // number, so forgetting `virt` here would reopen them as General.
        self.notes_open = false;
        self.closing = false;
    }

    /// Starts the close animation; `finished_closing` says when the menu can be taken away.
    pub fn request_close(&mut self) {
        self.closing = true;
    }

    /// Whether the close animation has run out.
    #[must_use]
    pub fn finished_closing(&self) -> bool {
        self.closing && self.open.value() < 0.03
    }

    /// The window's size now: it grows from a little under its full size as it opens.
    /// How open section `key` is: it eases toward open or shut, and starts at rest the first time it is seen.
    fn section_amount(&mut self, key: String, open: bool, dt: f32) -> f32 {
        let target = if open { 1.0 } else { 0.0 };
        let at = match self.sections.iter().position(|(k, _)| *k == key) {
            Some(at) => at,
            None => {
                self.sections.push((key, Spring::new(target, 22.0)));
                self.sections.len() - 1
            }
        };
        let spring = &mut self.sections[at].1;
        if self.prefs.animations {
            spring.set_target(target);
            spring.step(dt);
        } else {
            spring.snap(target);
        }
        spring.value().clamp(0.0, 1.0)
    }

    /// `p` with the panels made solid when the player reduced transparency.
    fn solid(&self, mut p: Palette) -> Palette {
        if self.prefs.reduce_transparency {
            p.panel[3] = 1.0;
        }
        p
    }

    fn zoom(&self) -> f32 {
        0.95 + 0.05 * self.open.value().clamp(0.0, 1.0)
    }

    /// The window's place now: centred, a little low while it fades in.
    fn window_place(&self, viewport: [f32; 2]) -> Vec2 {
        let o = window_origin(viewport);
        Vec2::new(o.x, o.y + (1.0 - self.open.value()) * px(8.0))
    }

    /// Cross-fades from the page that was open to the one now built: the window and sidebar stay, everything
    /// else of the old page fades out as the new one fades in.
    fn finish(&mut self, scene: Scene) -> Scene {
        let t = self.page.value().clamp(0.0, 1.0);
        let chrome = self.chrome.min(scene.primitives.len());
        self.last = Some((scene.clone(), chrome));
        if t >= 0.99 {
            self.outgoing = None;
        }
        let Some((old, old_chrome)) = self.outgoing.as_ref().filter(|_| t < 0.99) else {
            return scene;
        };
        let old_end = old.primitives.len().saturating_sub(1);
        let new_end = scene.primitives.len().saturating_sub(1);
        if *old_chrome > old_end || chrome > new_end {
            return scene;
        }
        let mut out = scene.clone();
        let mut prims: Vec<Primitive> = scene.primitives[..chrome].to_vec();
        prims.push(Primitive::PushOpacity(1.0 - t));
        prims.extend_from_slice(&old.primitives[*old_chrome..old_end]);
        prims.push(Primitive::PopOpacity);
        prims.push(Primitive::PushOpacity(t));
        prims.extend_from_slice(&scene.primitives[chrome..new_end]);
        prims.push(Primitive::PopOpacity);
        prims.extend_from_slice(&scene.primitives[new_end..]);
        out.primitives = prims;
        out
    }

    /// What floats above the page: the notifications popover.
    fn overlay(&mut self, d: &mut Painter) {
        let t = self.notes.value().clamp(0.0, 1.0);
        if t < 0.01 {
            return;
        }
        let p = d.p;
        let w = px(190.0);
        let h = px(74.0);
        let r = Rect::new(self.bell.right() - w + px(6.0), self.bell.y - h - px(10.0) + (1.0 - t) * px(8.0), w, h);
        d.scene.push(Primitive::PushOpacity(t));
        d.rect(r, if d.light { [1.0, 1.0, 1.0, 1.0] } else { [0.05, 0.05, 0.08, 1.0] }, Radii::all(px(RADII.sm)));
        d.ring(r, Radii::all(px(RADII.sm)), 0.3, d.veil(0.14));
        d.line(Rect::new(r.x + px(14.0), r.y + px(10.0), r.w - px(20.0), px(20.0)), "Notifications", px(text::LABEL.size), p.text, Align::Start);
        d.line(Rect::new(r.x + px(14.0), r.y + px(34.0), r.w - px(20.0), px(20.0)), "You are all caught up.", px(text::SMALL.size), p.muted, Align::Start);
        d.scene.push(Primitive::PopOpacity);
    }

    /// Where a click on a sidebar entry, the back arrow or the bell goes, when the toolkit handles it itself.
    fn route(&mut self, hit: Hit) -> Option<Vec<Action>> {
        match hit {
            Hit::Nav(n) => {
                self.notes_open = false;
                if n == menu_v2::EDIT_HUD {
                    // The HUD editor, the same as pressing the menu key a second time.
                    self.virt = None;
                    Some(vec![Action::Event("move".to_owned())])
                } else if n >= menu_v2::VIRTUAL_BASE {
                    self.virt = Some(n);
                    Some(vec![Action::Event("tab_6".to_owned())])
                } else {
                    self.virt = None;
                    None
                }
            }
            Hit::Back if self.virt.is_some() => {
                self.virt = None;
                Some(vec![Action::Event("tab_0".to_owned())])
            }
            Hit::Bell => {
                self.notes_open = !self.notes_open;
                Some(Vec::new())
            }
            _ => None,
        }
    }

    fn lit_amounts(&self) -> Vec<(Hit, f32)> {
        self.hot.iter().map(|(k, s)| (*k, s.value().clamp(0.0, 1.0))).collect()
    }

    fn scroll_step(&mut self, input: &Input, tab: usize) {
        let tab = self.virt.map_or(tab, |n| 1000 + n);
        self.notes.set_target(if self.notes_open { 1.0 } else { 0.0 });
        self.notes.step(input.dt);
        self.open.set_target(if self.closing { 0.0 } else { 1.0 });
        self.open.step(input.dt);
        self.clock += input.dt;
        if let Some((_, age)) = self.jump.as_mut() {
            *age += input.dt;
            if *age > JUMP_SECONDS {
                self.jump = None;
            }
        }
        self.page.set_target(1.0);
        self.page.step(input.dt);
        // With animations off the window is open or shut, and a page is there, at once.
        if !self.prefs.animations {
            self.open.snap(if self.closing { 0.0 } else { 1.0 });
            self.page.snap(1.0);
        }
        if self.hover != self.hover_seen {
            self.hover_seen = self.hover;
            self.hover_clock = 0.0;
        } else {
            self.hover_clock += input.dt;
        }
        if let Some(h) = self.hover {
            if !self.hot.iter().any(|(k, _)| *k == h) {
                self.hot.push((h, Spring::new(0.0, 26.0)));
            }
        }
        let hover = self.hover;
        for (k, s) in &mut self.hot {
            s.set_target(if hover == Some(*k) { 1.0 } else { 0.0 });
            s.step(input.dt);
        }
        self.hot.retain(|(k, s)| hover == Some(*k) || s.value() > 0.01);
        if self.tab != tab {
            if self.tab != usize::MAX {
                self.page.snap(0.0);
                self.outgoing = self.last.take();
            }
            self.tab = tab;
            self.scroll.snap(0.0);
            self.scroll_target = 0.0;
            self.searching = false;
        }
        let max = (self.content - self.view).max(0.0);
        self.scroll_target = (self.scroll_target - input.wheel * px(60.0)).clamp(0.0, max);
        self.drag_bar(input, max);
        self.scroll.set_target(self.scroll_target);
        self.scroll.step(input.dt);
    }

    /// Dragging the scroll bar: a press on the thumb holds it, a press on the track beside it centres the thumb there, and
    /// the content follows the pointer until the button is let go.
    fn drag_bar(&mut self, input: &Input, max: f32) {
        let Some((track, thumb)) = self.bar else {
            self.bar_grab = None;
            return;
        };
        if !input.held {
            self.bar_grab = None;
        }
        if input.pressed {
            // The track is thin, so its grab area is wider than it is drawn.
            let area = Rect::new(track.x - px(8.0), track.y, track.w + px(16.0), track.h);
            if let Some(p) = input.pointer.filter(|p| area.contains(*p)) {
                self.bar_grab = Some(if p.y >= thumb.y && p.y <= thumb.bottom() { p.y - thumb.y } else { thumb.h / 2.0 });
            }
        }
        if let (Some(grab), Some(p)) = (self.bar_grab, input.pointer) {
            let room = (track.h - thumb.h).max(1.0);
            let t = ((p.y - grab - track.y) / room).clamp(0.0, 1.0);
            self.scroll_target = t * max;
            self.scroll.snap(self.scroll_target);
        }
    }

    /// Search pill editing: a press on the pill starts it, any other press or Enter or Escape ends it.
    fn search_focus(&mut self, input: &Input) {
        let origin = window_origin(input.viewport);
        let pill = search_rect();
        let on_pill = input.pointer.is_some_and(|p| Rect::new(origin.x + pill.x, origin.y + pill.y, pill.w, pill.h).contains(p));
        if input.pressed {
            self.searching = on_pill;
        }
        if input.dismiss {
            self.searching = false;
        }
    }

    /// Hit tests the finished scene, tracks the press, and returns the control released on.
    fn pointer(&mut self, scene: &Scene, input: &Input) -> Option<Hit> {
        let hit = input.pointer.and_then(|p| scene.hit(p)).and_then(Hit::from_id);
        self.hover = hit;
        self.down = if input.pressed { hit } else { None };
        if input.pressed {
            self.pressed = hit;
        }
        if input.held {
            return None;
        }
        match (self.pressed.take(), hit) {
            (Some(down), Some(up)) if down == up => Some(up),
            _ => None,
        }
    }

    /// The toolkit's own page that is open, if one is.
    #[must_use]
    pub fn virtual_page(&self) -> Option<usize> {
        self.virt
    }

    /// Shows one of the toolkit's own pages (the guest then moves the tab to the General page that carries it).
    pub fn show_virtual(&mut self, page: usize) {
        self.virt = Some(page);
    }

    /// Whether a slider is being dragged.
    #[must_use]
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Whether a text field has the keyboard, so the text keys must be reserved for the menu.
    #[must_use]
    pub fn wants_text(&self) -> bool {
        self.field.is_some()
    }

    /// Runs one frame of the Mods page.
    pub fn frame(&mut self, settings: &Settings, state: &PanelState, input: Input) -> (Scene, Vec<Action>) {
        self.prefs = settings.menu_prefs.clone();
        let (cards, order, chips, active_chip, active_sort) = menu_v2::grid(settings, state);
        if self.glow.len() < cards.len() {
            self.glow.resize(cards.len(), Spring::new(0.0, 18.0));
        }
        self.scroll_step(&input, crate::menu_controls::MODS_PAGE);
        // A new filter, sort or search shows a different list, so it starts at the top.
        let key = (active_chip, active_sort, state.search_text().to_owned());
        if key != self.grid_key {
            if self.grid_key.0 != usize::MAX {
                self.scroll.snap(0.0);
                self.scroll_target = 0.0;
            }
            self.grid_key = key;
        }
        let hovered = hovered_card(self.hover, &order);
        for (i, glow) in self.glow.iter_mut().enumerate() {
            let on = hovered == Some(i);
            glow.set_target(if on { 1.0 } else { 0.0 });
            glow.step(input.dt);
        }
        self.search_focus(&input);
        let mut actions = Vec::new();
        self.update_card_drag(&input, &cards, &order, &mut actions);
        let lifted = self.card_drag.filter(|d| d.lifted);
        // While a card is lifted the others re-flow around the place it would take.
        let show: Vec<usize> = match lifted {
            Some(d) => {
                let mut shown = order.clone();
                if d.from < shown.len() {
                    let card = shown.remove(d.from);
                    shown.insert(d.target.min(shown.len()), card);
                }
                shown
            }
            None => order.clone(),
        };
        let scene = self.build_mods(state, &cards, &show, &chips, active_chip, active_sort, settings.menu_light, input);
        let scene = self.finish(scene);
        let click = self.pointer(&scene, &input);
        // A press that became a drag is not a click.
        if let Some(up) = click.filter(|_| !self.dragged) {
            let routed = self.route(up);
            let clicked = routed.unwrap_or_else(|| mods_click(up, &cards, &order, &chips));
            for action in clicked {
                match action {
                    // An effect's card shows that effect's page, as a sidebar entry shows its page.
                    Action::Event(id) if id == format!("flt_{}", menu_v2::SEARCH_CHIP) => {
                        self.virt = Some(menu_v2::SEARCH);
                        actions.push(Action::Event("tab_6".to_owned()));
                    }
                    Action::Event(id) if menu_v2::EFFECT_OPEN.contains(&id.as_str()) => {
                        let n = menu_v2::EFFECT_OPEN.iter().position(|open| *open == id).unwrap_or(0);
                        self.virt = Some(menu_v2::EFFECT_PAGE + n);
                        actions.push(Action::Event("tab_6".to_owned()));
                    }
                    other => actions.push(other),
                }
            }
        }
        if !input.held {
            self.dragged = false;
        }
        (scene, actions)
    }

    /// Starts, follows and ends a drag of a card: dropping it sends its new place.
    fn update_card_drag(&mut self, input: &Input, cards: &[vantage_ui::mods::Card<'_>], order: &[usize], actions: &mut Vec<Action>) {
        let origin = window_origin(input.viewport);
        let pointer = input.pointer.map(|p| Vec2::new(p.x - origin.x, p.y - origin.y));
        if input.pressed {
            self.card_drag = match (self.hover, pointer) {
                (Some(Hit::Card(n)), Some(p)) if n < order.len() => {
                    let cell = self.cells.get(n).copied().unwrap_or_default();
                    let top = cell.y + self.grid_view.y - self.scroll.value();
                    Some(CardDrag { card: order[n], from: n, start: p, grab: Vec2::new(p.x - (self.grid_view.x + cell.x), p.y - top), lifted: false, target: n })
                }
                _ => None,
            };
        }
        let Some(mut drag) = self.card_drag else { return };
        if !input.held {
            if drag.lifted && drag.target != drag.from {
                if let Some(card) = cards.get(drag.card) {
                    actions.push(Action::EventValue(format!("move_{}", card.id), drag.target as f32));
                }
            }
            self.card_drag = None;
            return;
        }
        let Some(p) = pointer else { return };
        if !drag.lifted && (p.x - drag.start.x).hypot(p.y - drag.start.y) >= DRAG_START {
            drag.lifted = true;
            self.dragged = true;
        }
        if drag.lifted {
            // The cell whose middle is nearest the pointer.
            let scroll = self.scroll.value();
            let nearest = self
                .cells
                .iter()
                .take(order.len())
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    let d = |r: &Rect| {
                        let c = Vec2::new(self.grid_view.x + r.x + r.w / 2.0, self.grid_view.y + r.y - scroll + r.h / 2.0);
                        (c.x - p.x).powi(2) + (c.y - p.y).powi(2)
                    };
                    d(a).total_cmp(&d(b))
                })
                .map_or(drag.from, |(i, _)| i);
            drag.target = nearest;
        }
        self.card_drag = Some(drag);
    }

    /// The window, sidebar, header and search pill common to every page. Returns the content pane.
    fn shell(&mut self, d: &mut Painter, title: &str, tab: usize, hint: &str, query: &str) -> [f32; 4] {
        let p = d.p;
        let [w, h] = window_px();
        d.rect(Rect::new(0.0, 0.0, w, h), p.panel, Radii::all(px(WINDOW_RADIUS)));
        d.ring(Rect::new(0.0, 0.0, w, h), Radii::all(px(WINDOW_RADIUS)), 0.3, d.veil(0.10));

        // Sidebar and logo, divided from the pages by a hairline.
        let side = px(SIDEBAR_WIDTH);
        // The sidebar is a lighter pane than the pages beside it.
        let lg = px(WINDOW_RADIUS);
        d.rect(Rect::new(0.0, 0.0, side, h), if d.p.panel[3] >= 1.0 { d.p.raised } else if d.light { [0.72, 0.76, 0.95, 0.35] } else { [0.09, 0.09, 0.11, 0.62] }, Radii { tl: lg, tr: 0.0, br: 0.0, bl: lg });
        d.rect(Rect::new(side, 0.0, 0.35, h), d.veil(0.12), Radii::default());
        let logo_w = side - px(space::XXL * 2.0);
        let logo = Rect::new(px(space::XXL), px(space::XL), logo_w, logo_w * vantage_ui::brand::SIZE[1] / vantage_ui::brand::SIZE[0]);
        let logo_rect = d.at(logo);
        for layer in vantage_ui::brand::LAYERS {
            d.scene.push(Primitive::Path {
                rect: logo_rect,
                view: vantage_ui::brand::SIZE,
                contours: layer.contours.iter().map(|c| c.to_vec()).collect(),
                // On the light theme the wordmark's pale colours are drawn dark so they can be read.
                color: if d.light { Color::hex(layer.rgb, 1.0).mix(Color::rgba(0.05, 0.06, 0.2, 1.0), 0.62) } else { Color::hex(layer.rgb, 1.0) },
                stroke: layer.stroke,
            });
        }
        let mut y = px(space::XXL * 3.0 - 6.0);
        let groups = menu_v2::gui_sidebar(tab, self.virt);
        // The entries share the room above the player: when there are more than fit, they are set closer together.
        let natural = groups.iter().map(|(heading, entries)| entries.len() as f32 * 28.0 + if heading.is_empty() { 0.0 } else { 18.0 } + 6.0).sum::<f32>();
        let room = (h - px(52.0) - px(space::S) - y) / px(1.0);
        let squeeze = (room / natural).clamp(0.7, 1.0);
        for (heading, entries) in groups {
            if !heading.is_empty() {
                d.text(Rect::new(px(space::XXL), y, side, px(20.0)), &heading.to_uppercase(), px(text::CAPTION.size), p.muted, Align::Start);
                y += px(18.0 * squeeze);
            }
            for (target, label, glyph, active) in entries {
                let row = Rect::new(px(space::XL), y, side - px(space::XL * 2.0), px(26.0 * squeeze.max(0.88)));
                let hit = Hit::Nav(target);
                if active {
                    d.rect(row, p.accent, Radii::all(px(RADII.sm)));
                } else {
                    d.rect(row, [1.0, 1.0, 1.0, 0.07 * d.amount(hit)], Radii::all(px(RADII.sm)));
                }
                let ink = if active { p.on_accent } else { p.text };
                d.glyph(Rect::new(row.x + px(space::M), row.y, px(24.0), row.h), glyph, px(22.0), ink);
                d.line(Rect::new(row.x + px(48.0), row.y, row.w - px(54.0), row.h), label, px(text::LABEL.size), ink, Align::Start);
                d.region(hit, row);
                y += px(28.0 * squeeze);
            }
            y += px(6.0 * squeeze);
        }

        // The player at the bottom of the sidebar.
        let foot = Rect::new(px(space::XL), h - px(52.0), side - px(space::XL * 2.0), px(40.0));
        d.rect(Rect::new(0.0, foot.y - px(space::S), side, 0.35), d.veil(0.12), Radii::default());
        // The signed-in player: their skin's head in the rounded square, else the empty square, and their name.
        let who = vantage_gui::bridge::player();
        let avatar = Rect::new(foot.x, foot.y, px(32.0), px(32.0));
        d.rect(avatar, p.dim, Radii::all(px(RADII.xs)));
        // The head fills the whole rounded square and takes its corners.
        let head = d.at(avatar);
        d.scene.push(Primitive::PlayerHead { rect: head, radius: px(RADII.xs) * d.zoom });
        let bell = Rect::new(foot.right() - px(26.0), foot.y + px(3.0), px(26.0), px(26.0));
        self.bell = bell;
        let bell_ink = d.hot(Hit::Bell, p.muted, p.text);
        d.rect(bell, [1.0, 1.0, 1.0, 0.08 * d.amount(Hit::Bell)], Radii::all(px(RADII.xs)));
        d.glyph(bell, Art::Bell, px(20.0), bell_ink);
        d.region(Hit::Bell, bell);
        // The two lines are centred on the square, the name above the version.
        let name: &str = who.as_deref().unwrap_or("Player");
        d.line(Rect::new(foot.x + px(42.0), foot.y + px(1.0), foot.w - px(70.0), px(20.0)), name, px(text::LABEL.size), p.text, Align::Start);
        d.line(Rect::new(foot.x + px(42.0), foot.y + px(17.0), foot.w, px(16.0)), concat!("Vantage ", env!("CARGO_PKG_VERSION")), px(text::CAPTION.size), p.muted, Align::Start);

        self.chrome = d.scene.primitives.len();
        // Header: arrow, title, search pill, close.
        let pane = vantage_ui::shell::content_rect();
        let back = Rect::new(pane[0] - px(space::S), px(space::XL), px(24.0), px(28.0));
        d.glyph(back, Art::LeftArrow, px(24.0), d.hot(Hit::Back, p.muted, p.text));
        d.region(Hit::Back, back);
        d.line(Rect::new(pane[0] + px(space::XXL), px(space::XL), px(300.0), px(28.0)), title, px(text::HEADING.size), p.highlight, Align::Start);
        let close = Rect::new(w - px(space::XXL + 28.0), px(space::XL), px(28.0), px(28.0));
        d.rect(close, [1.0, 1.0, 1.0, 0.09 * d.amount(Hit::Close)], Radii::all(px(RADII.xs)));
        d.glyph(close, Art::Close, px(26.0), p.text);
        d.region(Hit::Close, close);
        let pill = search_rect();
        d.rect(pill, if self.searching { p.dim } else { p.field }, Radii::all(px(RADII.xs)));
        d.ring(pill, Radii::all(px(RADII.xs)), 0.3, if self.searching { p.accent } else { d.veil(0.10) });
        d.glyph(Rect::new(pill.x + px(space::M), pill.y, px(18.0), pill.h), Art::Search, px(15.0), p.muted);
        if !self.searching {
            let (shown, ink) = if query.is_empty() { (hint, p.muted) } else { (query, p.text) };
            d.line(Rect::new(pill.x + px(30.0), pill.y, pill.w - px(36.0), pill.h), shown, px(text::SMALL.size), ink, Align::Start);
        }
        pane
    }

    #[allow(clippy::too_many_arguments)]
    fn build_mods(
        &mut self,
        state: &PanelState,
        cards: &[vantage_ui::mods::Card<'_>],
        order: &[usize],
        chips: &[(&str, usize)],
        active_chip: usize,
        active_sort: usize,
        light: bool,
        input: Input,
    ) -> Scene {
        let p = self.solid(if light { Palette::light() } else { Palette::dark() });
        let mut d = Painter { scene: Scene::new(), origin: self.window_place(input.viewport), p, hover: self.hover, lit_amounts: self.lit_amounts(), zoom: self.zoom(), light };
        d.scene.push(Primitive::PushOpacity(self.open.value()));
        let pane = self.shell(&mut d, "Mods", crate::menu_controls::MODS_PAGE, "Search mods...", state.search_text());

        // Chips and the sort segments.
        let chip_y = pane[1];
        let chip_h = px(28.0);
        let char_w = px(text::LABEL.size) * 0.62;
        let mut x = pane[0];
        for (n, (name, number)) in chips.iter().enumerate() {
            let glyph = match *name {
                "All" => Glyph::Art(Art::Layers),
                "Enabled" => Glyph::Art(Art::CheckCircle),
                "Favorites" => Glyph::Art(Art::Star),
                "HUD" => Glyph::Art(Art::Hud),
                "Visual" => Glyph::Art(Art::Paintbrush),
                "Mechanic" => Glyph::Art(Art::Qol),
                _ => Glyph::Art(Art::Lightning01),
            };
            let cw = name.chars().count() as f32 * char_w * 0.92 + px(20.0) + px(26.0);
            let on = *number == active_chip;
            let r = Rect::new(x, chip_y, cw, chip_h);
            let hit = Hit::Chip(n);
            let fill = if on { p.accent } else { d.hot(hit, p.raised, p.dim) };
            d.rect(r, fill, Radii::all(px(RADII.xs)));
            if !on {
                d.ring(r, Radii::all(px(RADII.xs)), 0.3, d.veil(0.10));
            }
            let ink = if on { p.on_accent } else { p.text };
            // The icon and the label are centred in the chip as one group.
            let label_w = name.chars().count() as f32 * char_w * 0.92;
            let group = px(18.0) + px(6.0) + label_w;
            let gx = r.x + (r.w - group) / 2.0;
            d.glyph(Rect::new(gx, r.y, px(18.0), r.h), glyph, px(17.0), ink);
            d.line(Rect::new(gx + px(24.0), r.y, label_w + px(12.0), r.h), name, px(text::LABEL.size), ink, Align::Start);
            d.region(hit, r);
            x += cw + px(space::XS);
        }
        // The sort switch: the grid own order, or A to Z, as a two-part box the highlight slides along.
        let seg_w = px(34.0);
        let switch = Rect::new(pane[0] + pane[2] - seg_w * 2.0 - px(4.0), chip_y, seg_w * 2.0 + px(4.0), chip_h);
        self.sort_slide.set_target(if active_sort == 1 { 1.0 } else { 0.0 });
        self.sort_slide.step(input.dt);
        d.rect(switch, p.field, Radii::all(px(RADII.xs)));
        d.ring(switch, Radii::all(px(RADII.xs)), 0.3, d.veil(0.10));
        let slide = self.sort_slide.value();
        d.rect(Rect::new(switch.x + px(2.0) + seg_w * slide, switch.y + px(2.0), seg_w, switch.h - px(4.0)), p.dim, Radii::all(px(RADII.xs - 2.0)));
        let mut tip: Option<(Rect, &str)> = None;
        for (n, tip_text) in ["Custom order", "A to Z"].iter().enumerate() {
            let r = Rect::new(switch.x + px(2.0) + seg_w * n as f32, switch.y, seg_w, switch.h);
            let hit = Hit::Sort(n);
            let on = (n == 1) == (active_sort == 1);
            let ink = if on { p.text } else { p.muted };
            if n == 0 {
                d.glyph(r, Art::DotsGrid, px(17.0), ink);
            } else {
                d.line(r, "Aa", px(text::LABEL.size), ink, Align::Centre);
            }
            d.region(hit, r);
            if self.hover == Some(hit) {
                tip = Some((r, tip_text));
            }
        }

        // The grid, scrolled and clipped.
        let grid_top = chip_y + chip_h + px(space::L);
        let view = Rect::new(pane[0], grid_top, pane[2], pane[1] + pane[3] - grid_top);
        let gap = px(space::M);
        let cell_w = (view.w - gap * (COLUMNS as f32 - 1.0)) / COLUMNS as f32;
        let (cells, content) = layout::grid(order.len(), [cell_w, cell_w * 0.56], gap, view.w);
        self.content = content;
        self.view = view.h;
        self.cells = cells.clone();
        self.grid_view = view;
        if self.card_pos.len() < cards.len() {
            self.card_pos.resize(cards.len(), [Spring::new(0.0, 20.0), Spring::new(0.0, 20.0)]);
            self.placed.resize(cards.len(), false);
        }
        let clip = d.at(view);
        d.scene.push(Primitive::PushClip { rect: clip, radii: Radii::default() });
        let scroll = self.scroll.value();
        let lifted = self.card_drag.filter(|c| c.lifted);
        let mut ghost: Option<(usize, usize)> = None;
        for (n, cell) in cells.iter().enumerate() {
            let Some(card) = order.get(n).and_then(|i| cards.get(*i)) else { continue };
            let index = order[n];
            // Each card eases toward its cell, so a filter, a sort or a drag re-flows the grid smoothly.
            let (tx, ty) = (view.x + cell.x, view.y + cell.y);
            let [sx, sy] = &mut self.card_pos[index];
            if !self.placed[index] {
                sx.snap(tx);
                sy.snap(ty);
                self.placed[index] = true;
            }
            sx.set_target(tx);
            sy.set_target(ty);
            sx.step(input.dt);
            sy.step(input.dt);
            if lifted.is_some_and(|c| c.card == index) {
                ghost = Some((n, index));
                continue;
            }
            let mut r = Rect::new(sx.value(), sy.value() - scroll, cell.w, cell.h);
            // A card being pressed sinks a little under the pointer.
            if self.pressed == Some(Hit::Card(n)) && input.held && !self.dragged {
                r = Rect::new(r.x + r.w * 0.012, r.y + r.h * 0.012, r.w * 0.976, r.h * 0.976);
            }
            if r.bottom() < view.y || r.y > view.bottom() {
                continue;
            }
            let glow = self.glow.get(index).map_or(0.0, Spring::value);
            let bar_h = r.h * 0.26;
            // The card is see-through: the blurred world shows through its body, which only brightens under the pointer.
            let lift = |c: Rgba, t: f32, alpha: f32| Color::rgba(c[0] + (1.0 - c[0]) * t, c[1] + (1.0 - c[1]) * t, c[2] + (1.0 - c[2]) * t, alpha);
            let top = lift(p.raised, 0.05 + glow * 0.08, 0.40 + glow * 0.08);
            let bottom = lift(p.raised, 0.02 + glow * 0.06, 0.32 + glow * 0.08);
            let body_rect = d.at(r);
            d.scene.push(Primitive::Rect {
                rect: body_rect,
                fill: Fill::Gradient { from: top, to: bottom, angle: 0.0 },
                radii: Radii::all(px(CARD_RADIUS)),
                border: Some(Border { width: 0.35, color: { let v = d.veil(0.13 + glow * 0.08); Color::rgba(v[0], v[1], v[2], v[3]) } }),
                shadow: None,
            });
            let bar = Rect::new(r.x, r.bottom() - bar_h, r.w, bar_h);
            let bar_rect = d.at(bar);
            d.scene.push(Primitive::Rect {
                rect: bar_rect,
                fill: Fill::Solid(color(if card.on { p.accent } else { p.dim })),
                radii: Radii::bottom(px(CARD_RADIUS)),
                border: None,
                shadow: None,
            });
            d.line(bar, card.name, px(text::LABEL.size * 1.15), if card.on { p.on_accent } else { p.text }, Align::Centre);
            // A soft shadow under the icon lifts it off the card, and an enabled card's dot glows.
            let icon_area = Rect::new(r.x, r.y + px(8.0), r.w, r.h - bar_h - px(8.0));
            let centre = icon_area.centre();
            let halo = d.at(Rect::new(centre.x - px(3.0), centre.y - px(3.0), px(6.0), px(6.0)));
            d.scene.push(Primitive::Rect {
                rect: halo,
                fill: Fill::Solid(Color::rgba(0.0, 0.0, 0.0, 0.0)),
                radii: Radii::all(px(3.0)),
                border: None,
                shadow: Some(vantage_gui::style::Shadow { offset: [0.0, 0.0], blur: px(64.0), color: Color::rgba(0.0, 0.0, 0.0, if d.light { 0.07 } else { 0.26 }) }),
            });
            match crate::mod_icons::kind(card.id) {
                crate::mod_icons::Kind::Preview => {
                    // A preview is centred in the card above its name bar and keeps clear of the corner buttons (the favourite
                    // star, the hide button and the dot) by the same room above and below. The keys are a narrow block in the middle,
                    // so they may use the whole height.
                    let body = Rect::new(r.x, r.y, r.w, bar.y - r.y);
                    let top = if card.id == "hud_keystrokes" { px(PREVIEW_KEYS_TOP) } else { px(PREVIEW_TOP) };
                    let room = Rect::new(body.x + px(PREVIEW_SIDE), body.y + top, body.w - px(PREVIEW_SIDE) * 2.0, body.h - top * 2.0);
                    previews::paint(&mut d, card.id, room, [0.92, 0.93, 1.0, 1.0]);
                }
                crate::mod_icons::Kind::Art(art) => d.glyph(icon_area, art, px(44.0), if d.light { [0.07, 0.08, 0.16, 1.0] } else { [0.74, 0.75, 0.88, 1.0] }),
                crate::mod_icons::Kind::Layered(art) => d.glyph(icon_area, vantage_gui::icons::Glyph::Layered(art), px(44.0), if d.light { [0.07, 0.08, 0.16, 1.0] } else { [0.74, 0.75, 0.88, 1.0] }),
                crate::mod_icons::Kind::Line(name) => d.glyph(icon_area, vantage_gui::icons::Glyph::Line(name), px(44.0), if d.light { [0.07, 0.08, 0.16, 1.0] } else { [0.74, 0.75, 0.88, 1.0] }),
                crate::mod_icons::Kind::Glyph => d.icon(icon_area, card.icon, px(54.0), if d.light { [0.07, 0.08, 0.16, 1.0] } else { [0.74, 0.75, 0.88, 1.0] }),
            }
            let dot = px(7.0);
            let dot_rect = d.at(Rect::new(r.right() - px(space::L) - dot, r.y + px(space::L), dot, dot));
            d.scene.push(Primitive::Rect {
                rect: dot_rect,
                fill: Fill::Solid(color(if card.on { p.accent } else { p.dim })),
                radii: Radii::all(dot / 2.0),
                border: None,
                shadow: card.on.then(|| vantage_gui::style::Shadow { offset: [0.0, 0.0], blur: px(7.0), color: Color::rgba(p.accent[0], p.accent[1], p.accent[2], 0.5) }),
            });
            if glow > 0.02 {
                let fade = |c: Rgba| [c[0], c[1], c[2], c[3] * glow];
                d.glyph(Rect::new(r.x + px(space::M), r.y + px(space::S), px(20.0), px(20.0)), if card.favorite { Art::StarFilled } else { Art::Star }, px(18.0), if card.favorite { fade(p.star) } else { fade(p.muted) });
                d.glyph(Rect::new(r.x + px(space::M + HIDE_OFFSET), r.y + px(space::S), px(20.0), px(20.0)), if card.hidden { Art::EyeOff } else { Art::Eye }, px(18.0), fade(p.muted));
            } else if card.favorite {
                d.glyph(Rect::new(r.x + px(space::M), r.y + px(space::S), px(20.0), px(20.0)), Art::StarFilled, px(18.0), p.star);
            }
            d.region(Hit::Card(n), Rect::new(r.x, r.y, r.w, r.h - bar_h));
            d.region(Hit::Switch(n), bar);
            d.region(Hit::Star(n), Rect::new(r.x + px(space::M - 2.0), r.y + px(space::S - 2.0), px(24.0), px(24.0)));
            d.region(Hit::Hide(n), Rect::new(r.x + px(space::M + HIDE_OFFSET - 2.0), r.y + px(space::S - 2.0), px(24.0), px(24.0)));
        }
        // The lifted card follows the pointer, a little see-through, over the others.
        if let (Some((_, index)), Some(drag), Some(pointer)) = (ghost, lifted, input.pointer) {
            if let Some(card) = cards.get(index) {
                let o = d.origin;
                let cell = cells.first().copied().unwrap_or_default();
                let r = Rect::new(pointer.x - o.x - drag.grab.x, pointer.y - o.y - drag.grab.y, cell.w, cell.h);
                d.scene.push(Primitive::PushOpacity(0.92));
                let bar_h = px(26.0);
                let rr = d.at(r);
                d.scene.push(Primitive::Rect {
                    rect: rr,
                    fill: Fill::Solid(color(p.raised)),
                    radii: Radii::all(px(RADII.md)),
                    border: Some(Border { width: 1.0, color: color(p.accent) }),
                    shadow: Some(vantage_gui::style::Shadow { offset: [0.0, 6.0], blur: 14.0, color: Color::rgba(0.0, 0.0, 0.0, 0.5) }),
                });
                let bar = Rect::new(r.x, r.bottom() - bar_h, r.w, bar_h);
                d.line(bar, card.name, px(text::LABEL.size), p.text, Align::Centre);
                d.icon(Rect::new(r.x, r.y + px(14.0), r.w, r.h - bar_h - px(14.0)), card.icon, px(46.0), p.text);
                d.scene.push(Primitive::PopOpacity);
            }
        }
        d.scene.push(Primitive::PopClip);
        self.bar = d.scrollbar(view, self.content, scroll);
        if let Some((anchor, text_shown)) = tip {
            let t = ((self.hover_clock - 0.35) / 0.15).clamp(0.0, 1.0);
            if t > 0.0 {
                let w = text_shown.chars().count() as f32 * char_w * 0.9 + px(26.0);
                let r = Rect::new(anchor.right() - w + px(10.0), anchor.bottom() + px(8.0), w, px(28.0));
                d.scene.push(Primitive::PushOpacity(t));
                d.rect(r, if d.light { [1.0, 1.0, 1.0, 0.97] } else { [0.05, 0.05, 0.08, 0.96] }, Radii::all(px(RADII.xs)));
                d.ring(r, Radii::all(px(RADII.xs)), 0.3, d.veil(0.14));
                d.line(r, text_shown, px(text::SMALL.size), p.text, Align::Centre);
                d.scene.push(Primitive::PopOpacity);
            }
        }
        self.overlay(&mut d);
        d.scene.push(Primitive::PopOpacity);
        d.scene
    }

    /// The colour picker: the page dimmed, and a card with the saturation and brightness square, the hue and opacity
    /// strips, the colour with its hex field, the swatches, Cancel and Apply.
    fn draw_picker(&mut self, d: &mut Painter, picker: &vantage_ui::picker::Picker<'_>) {
        use vantage_ui::picker as pk;
        let p = d.p;
        let [w, h] = window_px();
        let dim = self.acts.len();
        self.acts.push(Act::Press(pk::CLOSE.to_owned()));
        let t = self.pop[0].value().clamp(0.0, 1.0);
        d.rect(Rect::new(0.0, 0.0, w, h), [0.0, 0.0, 0.0, 0.55 * t], Radii::all(px(RADII.lg)));
        d.region(Hit::Act(dim), Rect::new(0.0, 0.0, w, h));
        // The card pops in: it fades up and grows from a little smaller.
        let base_zoom = d.zoom;
        d.scene.push(Primitive::PushOpacity(t));
        d.zoom = base_zoom * (0.94 + 0.06 * t);
        const WIDTH: f32 = 320.0;
        const PAD: f32 = 20.0;
        const INNER: f32 = WIDTH - PAD * 2.0;
        const SQUARE_H: f32 = 150.0;
        const BAR: f32 = 12.0;
        const SWATCH: [f32; 2] = [28.0, 20.0];
        const GAP: f32 = 6.0;
        let lists: Vec<(char, &[u32], usize)> = [('r', picker.recent, 8usize), ('f', picker.favorites, 8), ('p', picker.presets, 8)].into_iter().filter(|(_, list, _)| !list.is_empty()).collect();
        let swatch_rows: usize = lists.iter().map(|(_, list, per)| list.len().div_ceil(*per)).sum();
        let square_y = 52.0;
        let hue_y = square_y + SQUARE_H + 18.0;
        let opacity_y = hue_y + BAR + 16.0;
        let chroma_y = if picker.opacity.is_some() { opacity_y + 22.0 + BAR + 18.0 } else { opacity_y };
        // Chroma, when the colour can have it: a switch, and its speed while it is on.
        let chroma_h = picker.chroma.map_or(0.0, |c| if c.on { 74.0 } else { 40.0 });
        let colour_y = chroma_y + chroma_h;
        let swatch_y = colour_y + 36.0 + 16.0;
        let height = swatch_y + swatch_rows as f32 * (SWATCH[1] + GAP) + 14.0 + 26.0 + PAD;
        let card = Rect::new((w - px(WIDTH)) / 2.0, ((h - px(height)) / 2.0).max(px(space::S)), px(WIDTH), px(height));
        // A press on the card itself does nothing: it must not reach the dimming behind.
        let hold = self.acts.len();
        self.acts.push(Act::Dismiss);
        let card_radius = Radii::all(px(RADII.lg));
        d.rect(card, p.panel, card_radius);
        d.rect(card, p.raised, card_radius);
        d.ring(card, card_radius, 0.5, d.veil(0.16));
        d.region(Hit::Act(hold), card);
        let at = |dx: f32, dy: f32, ww: f32, hh: f32| Rect::new(card.x + px(dx), card.y + px(dy), px(ww), px(hh));
        d.line(at(PAD, 14.0, INNER - 30.0, 28.0), picker.title, px(text::HEADING.size), p.highlight, Align::Start);
        let close = at(WIDTH - PAD - 24.0, 16.0, 24.0, 24.0);
        let n = self.acts.len();
        self.acts.push(Act::Press(pk::CLOSE.to_owned()));
        let hit = Hit::Act(n);
        d.glyph(close, Art::Close, px(16.0), d.hot(hit, p.muted, p.text));
        d.region(hit, close);

        let [hue, sat, val] = picker.hsv;
        let rgb4 = |c: [f32; 3], a: f32| [c[0], c[1], c[2], a];
        let hue_rgb = (picker.to_rgb)(hue, 1.0, 1.0);
        let now = (picker.to_rgb)(hue, sat, val);
        // A gradient over `r` between two colours, with the shape's own rounded corners.
        let gradient = |d: &mut Painter, r: Rect, radii: Radii, from: Rgba, to: Rgba, angle: f32| {
            let rect = d.at(r);
            d.scene.push(Primitive::Rect { rect, fill: Fill::Gradient { from: color(from), to: color(to), angle }, radii, border: None, shadow: None });
        };
        // A round handle: a ring of the page's light over a thin dark one, so it reads on any colour.
        let handle = |d: &mut Painter, centre: Vec2, size: f32, fill: Option<Rgba>| {
            let r = Rect::new(centre.x - size / 2.0, centre.y - size / 2.0, size, size);
            if let Some(fill) = fill {
                d.rect(r, fill, Radii::all(size / 2.0));
            }
            d.ring(Rect::new(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0), Radii::all(size / 2.0 + 1.0), 1.0, [0.0, 0.0, 0.0, 0.45]);
            d.ring(r, Radii::all(size / 2.0), 2.5, [1.0, 1.0, 1.0, 1.0]);
        };
        // The square: the hue, then white fading out to the right, then black fading in downwards.
        let square = at(PAD, square_y, INNER, SQUARE_H);
        let square_radius = px(RADII.sm);
        d.rect(square, rgb4(hue_rgb, 1.0), Radii::all(square_radius));
        gradient(d, square, Radii::all(square_radius), [1.0, 1.0, 1.0, 1.0], rgb4(hue_rgb, 0.0), 270.0);
        gradient(d, square, Radii::all(square_radius), [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], 0.0);
        d.ring(square, Radii::all(square_radius), 1.0, d.veil(0.18));
        let n = self.acts.len();
        self.acts.push(Act::Square { across: pk::SAT.to_owned(), down: pk::VALUE.to_owned(), area: square });
        d.region(Hit::Act(n), square);
        handle(d, Vec2::new(square.x + square.w * sat, square.y + square.h * (1.0 - val)), px(16.0), None);

        // The hue strip: six fades round the colour wheel, a pill with a round handle.
        let strip_hit = |card_y: f32| at(PAD - 6.0, card_y - 6.0, INNER + 12.0, BAR + 12.0);
        let hue_strip = at(PAD, hue_y, INNER, BAR);
        let stops = [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
        // The ends are round caps of the end colour; the fades run between them, so nothing sticks out of the pill.
        let cap = hue_strip.h / 2.0;
        let inner = Rect::new(hue_strip.x + cap, hue_strip.y, hue_strip.w - cap * 2.0, hue_strip.h);
        let seg = inner.w / 6.0;
        d.rect(Rect::new(hue_strip.x, hue_strip.y, cap * 2.0, hue_strip.h), rgb4(stops[0], 1.0), Radii::all(cap));
        d.rect(Rect::new(hue_strip.right() - cap * 2.0, hue_strip.y, cap * 2.0, hue_strip.h), rgb4(stops[6], 1.0), Radii::all(cap));
        for (i, pair) in stops.windows(2).enumerate() {
            gradient(d, Rect::new(inner.x + seg * i as f32, inner.y, seg + 0.5, inner.h), Radii::default(), rgb4(pair[0], 1.0), rgb4(pair[1], 1.0), 270.0);
        }
        let n = self.acts.len();
        self.acts.push(Act::Slider { id: pk::HUE.to_owned(), track: hue_strip, min: 0.0, max: 1.0, step: 0.002 });
        d.region(Hit::Act(n), strip_hit(hue_y));
        handle(d, Vec2::new(hue_strip.x + hue_strip.w * hue, hue_strip.y + hue_strip.h / 2.0), px(16.0), Some(rgb4(hue_rgb, 1.0)));

        // Opacity: its name and value, then a strip from clear to the colour over a chequer.
        if let Some(opacity) = picker.opacity {
            d.line(at(PAD, opacity_y, 120.0, 22.0), "Opacity", px(text::SMALL.size), p.muted, Align::Start);
            let value = at(WIDTH - PAD - 64.0, opacity_y - 1.0, 64.0, 24.0);
            d.rect(value, p.field, Radii::all(px(RADII.xs)));
            d.line(value, &format!("{opacity} %"), px(text::SMALL.size), p.text, Align::Centre);
            let strip = at(PAD, opacity_y + 30.0, INNER, BAR);
            // A light pill with a chequer between its round ends, then the colour fading in over it.
            let pill = Radii::all(px(BAR / 2.0));
            d.rect(strip, [0.82, 0.82, 0.86, 1.0], pill);
            let cell = px(6.0);
            let (from, to) = (strip.x + px(BAR / 2.0), strip.right() - px(BAR / 2.0));
            let mut i = 0;
            while from + i as f32 * cell < to {
                let x = from + i as f32 * cell;
                for j in 0..2 {
                    if (i + j) % 2 == 1 {
                        d.rect(Rect::new(x, strip.y + j as f32 * cell, cell.min(to - x), cell), [0.5, 0.5, 0.56, 1.0], Radii::default());
                    }
                }
                i += 1;
            }
            gradient(d, strip, pill, rgb4(now, 0.0), rgb4(now, 1.0), 270.0);
            let n = self.acts.len();
            self.acts.push(Act::Slider { id: pk::OPACITY.to_owned(), track: strip, min: 0.0, max: 100.0, step: 1.0 });
            d.region(Hit::Act(n), strip_hit(opacity_y + 30.0));
            handle(d, Vec2::new(strip.x + strip.w * opacity as f32 / 100.0, strip.y + strip.h / 2.0), px(16.0), Some(rgb4(now, 1.0)));
        }

        // Chroma: the colour cycles through the rainbow, at the speed set under it.
        if let Some(chroma) = picker.chroma {
            d.line(at(PAD, chroma_y, 120.0, 28.0), "Chroma", px(text::SMALL.size), p.text, Align::Start);
            let (tw, th) = (px(40.0), px(22.0));
            let track = at(WIDTH - PAD - 40.0, chroma_y + 3.0, 40.0, 22.0);
            let spring = self.knobs.entry("picker_chroma".to_owned()).or_insert_with(|| Spring::new(if chroma.on { 1.0 } else { 0.0 }, 26.0));
            spring.set_target(if chroma.on { 1.0 } else { 0.0 });
            spring.step(0.016);
            let t = spring.value();
            let fill = color(p.dim).mix(color(p.accent), t);
            let rect = d.at(track);
            d.scene.push(Primitive::Rect { rect, fill: Fill::Solid(fill), radii: Radii::all(th / 2.0), border: None, shadow: None });
            let knob = px(16.0);
            d.rect(Rect::new(track.x + px(3.0) + (tw - knob - px(6.0)) * t, track.y + (th - knob) / 2.0, knob, knob), p.highlight, Radii::all(knob / 2.0));
            d.line(Rect::new(track.x - px(38.0), track.y, px(34.0), th), if chroma.on { "On" } else { "Off" }, px(text::CAPTION.size), p.muted, Align::End);
            let n = self.acts.len();
            self.acts.push(Act::Toggle { id: "chroma_on".to_owned(), on: chroma.on });
            d.region(Hit::Act(n), Rect::new(track.x - px(40.0), track.y - px(4.0), tw + px(40.0), th + px(8.0)));
            if chroma.on {
                d.line(at(PAD, chroma_y + 36.0, 80.0, 28.0), "Speed", px(text::SMALL.size), p.muted, Align::Start);
                let bar = at(PAD + 70.0, chroma_y + 48.0, INNER - 70.0, 4.0);
                let frac = if chroma.max > chroma.min { ((chroma.speed - chroma.min) / (chroma.max - chroma.min)).clamp(0.0, 1.0) } else { 0.0 };
                d.rect(bar, p.dim, Radii::all(px(2.0)));
                d.rect(Rect::new(bar.x, bar.y, bar.w * frac, bar.h), p.accent, Radii::all(px(2.0)));
                let n = self.acts.len();
                self.acts.push(Act::Slider { id: "chroma_speed".to_owned(), track: bar, min: chroma.min, max: chroma.max, step: chroma.step });
                d.region(Hit::Act(n), Rect::new(bar.x - px(6.0), bar.y - px(10.0), bar.w + px(12.0), bar.h + px(20.0)));
                let k = px(14.0);
                d.rect(Rect::new(bar.x + bar.w * frac - k / 2.0, bar.y + bar.h / 2.0 - k / 2.0, k, k), p.highlight, Radii::all(k / 2.0));
            }
        }

        // The colour, its hex field and Save.
        let swatch = at(PAD, colour_y, 36.0, 36.0);
        d.rect(swatch, rgb4(now, 1.0), Radii::all(px(RADII.sm)));
        d.ring(swatch, Radii::all(px(RADII.sm)), 1.0, d.veil(0.18));
        let hex = at(PAD + 46.0, colour_y, INNER - 46.0 - 66.0, 36.0);
        let n = self.acts.len();
        self.acts.push(Act::Field { id: pk::HEX.to_owned(), text: picker.hex.to_owned() });
        let hit = Hit::Act(n);
        let editing = self.field.as_ref().is_some_and(|(id, _)| id == pk::HEX);
        d.rect(hex, if editing { p.dim } else { d.hot(hit, p.field, p.dim) }, Radii::all(px(RADII.sm)));
        if editing {
            d.ring(hex, Radii::all(px(RADII.sm)), 1.0, p.accent);
        }
        d.line(Rect::new(hex.x + px(12.0), hex.y, px(16.0), hex.h), "#", px(text::SMALL.size), p.muted, Align::Start);
        let caret = editing && (self.clock * 2.0) as u32 % 2 == 0;
        let shown = if caret { format!("{}|", picker.hex) } else { picker.hex.to_owned() };
        d.line(Rect::new(hex.x + px(30.0), hex.y, hex.w - px(30.0), hex.h), &shown, px(text::SMALL.size), p.text, Align::Start);
        d.region(hit, hex);
        let save = at(WIDTH - PAD - 56.0, colour_y, 56.0, 36.0);
        let n = self.acts.len();
        self.acts.push(Act::Press(pk::SAVE.to_owned()));
        let hit = Hit::Act(n);
        d.rect(save, if picker.saved { p.accent } else { d.hot(hit, p.field, p.dim) }, Radii::all(px(RADII.sm)));
        d.line(save, if picker.saved { "Saved" } else { "Save" }, px(text::SMALL.size), if picker.saved { p.on_accent } else { p.text }, Align::Centre);
        d.region(hit, save);

        // The swatches: the recent colours, the saved ones, then the presets.
        let mut row_y = swatch_y;
        for (kind, list, per_row) in lists {
            for (i, rgb) in list.iter().enumerate() {
                let (cx, cy) = (PAD + (i % per_row) as f32 * (SWATCH[0] + GAP), row_y + (i / per_row) as f32 * (SWATCH[1] + GAP));
                let r = at(cx, cy, SWATCH[0], SWATCH[1]);
                let fill = [(rgb >> 16 & 255) as f32 / 255.0, (rgb >> 8 & 255) as f32 / 255.0, (rgb & 255) as f32 / 255.0, 1.0];
                let n = self.acts.len();
                self.acts.push(Act::Press(format!("cp_{kind}{i}")));
                let hit = Hit::Act(n);
                d.rect(r, fill, Radii::all(px(RADII.xs)));
                d.ring(r, Radii::all(px(RADII.xs)), 1.0, d.hot(hit, d.veil(0.18), d.veil(0.9)));
                d.region(hit, r);
            }
            row_y += list.len().div_ceil(per_row) as f32 * (SWATCH[1] + GAP);
        }
        // Cancel and Apply along the bottom.
        let by = height - PAD - 26.0;
        for (label, id, x, accent) in [("Cancel", pk::CLOSE, WIDTH - PAD - 96.0 * 2.0 - 8.0, false), ("Apply", pk::APPLY, WIDTH - PAD - 96.0, true)] {
            let r = at(x, by, 96.0, 28.0);
            let n = self.acts.len();
            self.acts.push(Act::Press(id.to_owned()));
            let hit = Hit::Act(n);
            d.rect(r, if accent { d.hot(hit, p.accent, color_up(p.accent)) } else { d.hot(hit, p.field, p.dim) }, Radii::all(px(RADII.sm)));
            d.line(r, label, px(text::SMALL.size), if accent { p.on_accent } else { p.text }, Align::Centre);
            d.region(hit, r);
        }
        d.zoom = base_zoom;
        d.scene.push(Primitive::PopOpacity);
    }

    /// The open row's menu: Reset to default, and Unbind for a key.
    fn draw_row_menu(&mut self, d: &mut Painter) {
        let Some(menu) = self.row_menu.clone() else { return };
        let mut items = vec![("Reset to default".to_owned(), format!("{}_reset", menu.id), menu.changed)];
        if menu.key {
            items.push(("Unbind".to_owned(), format!("{}_unbind", menu.id), true));
        }
        self.draw_item_menu(d, menu.at, items);
    }

    /// A menu of items, each a name, the event it sends and whether it can be used, opening at `at` over a dismissing
    /// layer.
    fn draw_item_menu(&mut self, d: &mut Painter, at: Vec2, items: Vec<(String, String, bool)>) {
        let p = d.p;
        let [w, h] = window_px();
        let dismiss = self.acts.len();
        self.acts.push(Act::Dismiss);
        d.region(Hit::Act(dismiss), Rect::new(0.0, 0.0, w, h));
        let (card_w, item_h) = (px(170.0), px(30.0));
        let card_h = items.len() as f32 * item_h + px(space::S * 2.0);
        // It fades in and settles down from a little above.
        let t = self.pop[2].value().clamp(0.0, 1.0);
        d.scene.push(Primitive::PushOpacity(t));
        let card = Rect::new((at.x + px(22.0) - card_w).clamp(px(space::S), w - card_w - px(space::S)), at.y.min(h - card_h - px(space::S)) - (1.0 - t) * px(8.0), card_w, card_h);
        d.rect(card, p.panel, Radii::all(px(RADII.sm)));
        d.rect(card, p.raised, Radii::all(px(RADII.sm)));
        d.ring(card, Radii::all(px(RADII.sm)), 0.5, d.veil(0.16));
        for (i, (label, event, enabled)) in items.into_iter().enumerate() {
            let r = Rect::new(card.x + px(space::XS), card.y + px(space::S) + i as f32 * item_h, card.w - px(space::XS * 2.0), item_h);
            if enabled {
                let n = self.acts.len();
                self.acts.push(Act::Press(event));
                let hit = Hit::Act(n);
                d.rect(r, d.hot(hit, [0.0; 4], p.dim), Radii::all(px(RADII.xs)));
                d.line(Rect::new(r.x + px(space::M), r.y, r.w, r.h), &label, px(text::SMALL.size), p.text, Align::Start);
                d.region(hit, r);
            } else {
                d.line(Rect::new(r.x + px(space::M), r.y, r.w, r.h), &label, px(text::SMALL.size), d.veil(0.30), Align::Start);
            }
        }
        d.scene.push(Primitive::PopOpacity);
    }

    /// The Profiles page: tabs for all profiles and favourites, a card to make one and a card for each, with the
    /// profile last made or applied outlined. Returns the y below the cards.
    fn draw_profiles(&mut self, d: &mut Painter, settings: &Settings, state: &PanelState, view: Rect, top: f32) -> f32 {
        let p = d.p;
        // A rename ends when its field does.
        if self.renaming.is_some() && !self.field.as_ref().is_some_and(|(id, _)| id.starts_with("prof_rename_")) {
            self.renaming = None;
        }
        let entries = state.profile_entries();
        let chip_h = px(28.0);
        let mut x = view.x;
        for (n, name) in ["All profiles", "Favorites"].into_iter().enumerate() {
            let w = name.chars().count() as f32 * px(text::LABEL.size) * 0.56 + px(30.0);
            let r = Rect::new(x, top, w, chip_h);
            let at = self.acts.len();
            self.acts.push(Act::Press(format!("prof_tab_{n}")));
            let hit = Hit::Act(at);
            let on = self.prof_tab == n;
            d.rect(r, if on { p.accent } else { d.hot(hit, p.raised, p.dim) }, Radii::all(px(RADII.xs)));
            d.line(r, name, px(text::LABEL.size), if on { p.on_accent } else { p.text }, Align::Centre);
            d.region(hit, r);
            x += w + px(space::XS);
        }
        let codes = "Import or share a code";
        let w = codes.chars().count() as f32 * px(text::SMALL.size) * 0.6 + px(28.0);
        let r = Rect::new(view.right() - w, top, w, chip_h);
        // Whether a profile keeps the game's own key bindings too.
        let separate = settings.menu_prefs.separate_controls;
        let label = "Separate controls";
        let sw = label.chars().count() as f32 * px(text::SMALL.size) * 0.6 + px(28.0);
        // Opening the folder the profiles are kept in.
        let folder = "Open folder";
        let fw = folder.chars().count() as f32 * px(text::SMALL.size) * 0.6 + px(28.0);
        let open = Rect::new(r.x - px(space::XS) - fw, top, fw, chip_h);
        let at = self.acts.len();
        self.acts.push(Act::Press("prof_open".to_owned()));
        let hit = Hit::Act(at);
        d.rect(open, d.hot(hit, p.raised, p.dim), Radii::all(px(RADII.xs)));
        d.line(open, folder, px(text::SMALL.size), p.text, Align::Centre);
        d.region(hit, open);
        // Making profiles of the zips put in the imports folder.
        let zips = "Import zips";
        let zw = zips.chars().count() as f32 * px(text::SMALL.size) * 0.6 + px(28.0);
        let import = Rect::new(open.x - px(space::XS) - zw, top, zw, chip_h);
        let at = self.acts.len();
        self.acts.push(Act::Press("prof_import".to_owned()));
        let hit = Hit::Act(at);
        d.rect(import, d.hot(hit, p.raised, p.dim), Radii::all(px(RADII.xs)));
        d.line(import, zips, px(text::SMALL.size), p.text, Align::Centre);
        d.region(hit, import);
        let chip = Rect::new(import.x - px(space::XS) - sw, top, sw, chip_h);
        let at = self.acts.len();
        self.acts.push(Act::Press("prof_controls".to_owned()));
        let hit = Hit::Act(at);
        d.rect(chip, if separate { p.accent } else { d.hot(hit, p.raised, p.dim) }, Radii::all(px(RADII.xs)));
        d.line(chip, label, px(text::SMALL.size), if separate { p.on_accent } else { p.text }, Align::Centre);
        d.region(hit, chip);
        let at = self.acts.len();
        self.acts.push(Act::Press("prof_to_codes".to_owned()));
        let hit = Hit::Act(at);
        d.rect(r, d.hot(hit, p.raised, p.dim), Radii::all(px(RADII.xs)));
        d.line(r, codes, px(text::SMALL.size), p.text, Align::Centre);
        d.region(hit, r);
        let y = top + chip_h + px(space::L);

        let query = state.option_query().to_lowercase();
        let shown: Vec<usize> = (0..entries.len())
            .filter(|n| self.prof_tab == 0 || entries[*n].starred)
            .filter(|n| query.is_empty() || entries[*n].name.to_lowercase().contains(&query))
            .collect();
        let create = self.prof_tab == 0 && query.is_empty();
        let (cols, gap, height) = (3, px(space::M), px(132.0));
        let width = (view.w - gap * (cols - 1) as f32) / cols as f32;
        let count = shown.len() + usize::from(create);
        for cell in 0..count {
            let card = Rect::new(view.x + (cell % cols) as f32 * (width + gap), y + (cell / cols) as f32 * (height + gap), width, height);
            if create && cell == 0 {
                self.draw_create_card(d, state, card);
            } else {
                let n = shown[cell - usize::from(create)];
                let active = settings.menu_prefs.active_profile.as_deref() == Some(entries[n].name.as_str());
                let binding = state.profile_capturing() == Some(entries[n].name.as_str());
                self.draw_profile_card(d, &entries[n], active, binding, card, n);
            }
        }
        let mut bottom = y + count.div_ceil(cols).max(1) as f32 * (height + gap);
        if shown.is_empty() && !create {
            let note = if query.is_empty() { "No favorite profiles." } else { "No profiles match." };
            d.line(Rect::new(view.x, y, view.w, px(40.0)), note, px(text::SMALL.size), p.muted, Align::Start);
            bottom = y + px(48.0);
        }
        bottom
    }

    /// The card that makes a profile from the settings as they are, under the name typed in it.
    fn draw_create_card(&mut self, d: &mut Painter, state: &PanelState, card: Rect) {
        let p = d.p;
        let radius = Radii::all(px(RADII.md));
        d.rect(card, p.raised, radius);
        d.ring(card, radius, 1.0, d.veil(0.16));
        let pad = px(space::L);
        d.line(Rect::new(card.x + pad, card.y + px(10.0), card.w - pad * 2.0, px(24.0)), "New profile", px(text::LABEL.size), p.text, Align::Start);
        let field = Rect::new(card.x + pad, card.y + px(42.0), card.w - pad * 2.0, px(28.0));
        let at = self.acts.len();
        self.acts.push(Act::Field { id: "prof_new".to_owned(), text: state.profile_name().to_owned() });
        let hit = Hit::Act(at);
        let editing = self.field.as_ref().is_some_and(|(id, _)| id == "prof_new");
        d.rect(field, if editing { p.dim } else { d.hot(hit, p.field, p.dim) }, Radii::all(px(RADII.xs)));
        if editing {
            d.ring(field, Radii::all(px(RADII.xs)), 1.0, p.accent);
        }
        let typed = self.field.as_ref().filter(|(id, _)| id == "prof_new").map_or_else(|| state.profile_name().to_owned(), |(_, text)| text.clone());
        let caret = editing && (self.clock * 2.0) as u32 % 2 == 0;
        let (shown, ink) = if typed.is_empty() && !editing { ("Enter a name".to_owned(), p.muted) } else { (if caret { format!("{typed}|") } else { typed }, p.text) };
        d.line(Rect::new(field.x + px(10.0), field.y, field.w - px(10.0), field.h), &shown, px(text::SMALL.size), ink, Align::Start);
        d.region(hit, field);
        let button = Rect::new(card.x + pad, card.bottom() - px(36.0), card.w - pad * 2.0, px(26.0));
        let at = self.acts.len();
        self.acts.push(Act::Press("prof_create".to_owned()));
        let hit = Hit::Act(at);
        d.rect(button, d.hot(hit, p.accent, color_up(p.accent)), Radii::all(px(RADII.xs)));
        d.line(button, "Create", px(text::SMALL.size), p.on_accent, Align::Centre);
        d.region(hit, button);
    }

    /// One profile: its icon, name and state, a star, and a menu of what can be done with it. A press on the card
    /// applies it.
    fn draw_profile_card(&mut self, d: &mut Painter, entry: &crate::profile_store::Entry, active: bool, binding: bool, card: Rect, slot: usize) {
        let p = d.p;
        let radius = Radii::all(px(RADII.md));
        let name = entry.name.clone();
        let at = self.acts.len();
        self.acts.push(Act::Press(format!("prof_apply_{slot}")));
        let body = Hit::Act(at);
        d.rect(card, d.hot(body, p.raised, color_up(p.raised)), radius);
        if active {
            d.ring(card, radius, 2.5, p.accent);
        } else {
            d.ring(card, radius, 1.0, d.veil(0.16));
        }
        d.region(body, card);
        let pad = px(space::L);
        let icon = PROFILE_ICONS[usize::from(entry.icon).min(PROFILE_ICONS.len() - 1)];
        d.glyph(Rect::new(card.x + pad, card.y + pad, px(30.0), px(30.0)), icon, px(26.0), if active { p.accent } else { p.text });
        let label = Rect::new(card.x + pad, card.y + px(54.0), card.w - pad * 2.0, px(24.0));
        if self.renaming == Some(slot) {
            let at = self.acts.len();
            self.acts.push(Act::Field { id: format!("prof_rename_{slot}"), text: name.clone() });
            let hit = Hit::Act(at);
            let shown = self.field.as_ref().filter(|(id, _)| *id == format!("prof_rename_{slot}")).map_or_else(|| name.clone(), |(_, text)| text.clone());
            let caret = (self.clock * 2.0) as u32 % 2 == 0;
            d.rect(label, p.dim, Radii::all(px(RADII.xs)));
            d.ring(label, Radii::all(px(RADII.xs)), 1.0, p.accent);
            d.line(Rect::new(label.x + px(8.0), label.y, label.w - px(8.0), label.h), &if caret { format!("{shown}|") } else { shown }, px(text::SMALL.size), p.text, Align::Start);
            d.region(hit, label);
        } else {
            d.line(label, &name, px(text::LABEL.size), p.text, Align::Start);
        }
        let state = if active { "Active" } else { "Saved" };
        d.line(Rect::new(card.x + pad, card.y + px(78.0), card.w - pad * 2.0, px(20.0)), state, px(text::CAPTION.size), if active { p.accent } else { p.muted }, Align::Start);
        // The key that switches to this profile while playing.
        let key = Rect::new(card.x + pad, card.bottom() - pad - px(24.0), px(104.0), px(24.0));
        let at = self.acts.len();
        self.acts.push(Act::Press(format!("prof_key_{slot}")));
        let hit = Hit::Act(at);
        d.rect(key, if binding { p.accent } else { d.hot(hit, p.field, p.dim) }, Radii::all(px(RADII.xs)));
        let shown = if binding { "Press a key...".to_owned() } else if entry.key.is_empty() { "Add key".to_owned() } else { entry.key.clone() };
        d.line(key, &shown, px(text::CAPTION.size), if binding { p.on_accent } else if entry.key.is_empty() { p.muted } else { p.text }, Align::Centre);
        d.region(hit, key);
        // The star.
        let starred = entry.starred;
        let star = Rect::new(card.right() - pad - px(20.0), card.y + pad, px(20.0), px(20.0));
        let at = self.acts.len();
        self.acts.push(Act::Press(format!("prof_star_{slot}")));
        let hit = Hit::Act(at);
        d.glyph(star, if starred { Art::StarFilled } else { Art::Star }, px(18.0), if starred { p.star } else { d.hot(hit, p.muted, p.text) });
        d.region(hit, star);
        // The menu.
        let dots = Rect::new(card.right() - pad - px(22.0), card.bottom() - pad - px(22.0), px(22.0), px(22.0));
        let at = self.acts.len();
        self.acts.push(Act::CardMenu(CardMenu { slot, name: name.clone(), starred, at: Vec2::new(dots.x, dots.bottom()) }));
        let hit = Hit::Act(at);
        d.glyph(dots, Art::DotsVertical, px(18.0), d.hot(hit, p.muted, p.text));
        d.region(hit, dots);
    }

    /// The open card's menu.
    fn draw_card_menu(&mut self, d: &mut Painter) {
        let Some(menu) = self.card_menu.clone() else { return };
        let n = menu.slot;
        let items = vec![
            ("Apply".to_owned(), format!("prof_apply_{n}"), true),
            ("Save settings here".to_owned(), format!("prof_save_{n}"), true),
            ("Rename".to_owned(), format!("prof_rename_go_{n}"), true),
            ("Change icon".to_owned(), format!("prof_icon_{n}"), true),
            (if menu.starred { "Remove favorite" } else { "Favorite" }.to_owned(), format!("prof_star_{n}"), true),
            ("Clone".to_owned(), format!("prof_clone_{n}"), true),
            ("Share code".to_owned(), format!("prof_share_{n}"), true),
            ("Export as zip".to_owned(), format!("prof_export_{n}"), true),
            ("Delete".to_owned(), format!("prof_delete_{n}"), true),
        ];
        self.draw_item_menu(d, menu.at, items);
    }

    /// Runs one frame of a settings page.
    pub fn page_frame(&mut self, settings: &Settings, state: &PanelState, tab: usize, input: Input) -> (Scene, Vec<Action>) {
        self.prefs = settings.menu_prefs.clone();
        self.scroll_step(&input, tab);
        self.search_focus(&input);
        let origin = window_origin(input.viewport);
        let mut actions = Vec::new();
        self.pre_input(&input, origin, &mut actions);
        let scene = match self.virt {
            Some(n) => menu_v2::with_virtual(settings, state, n, &mut |page| self.build_page(settings, state, tab, page, input)),
            None => menu_v2::with_page(settings, state, tab, &mut |page| self.build_page(settings, state, tab, page, input)),
        };
        let scene = self.finish(scene);
        self.post_input(&scene, &input, origin, &mut actions);
        (scene, actions)
    }

    /// The part of a frame that comes before the scene is built: a slider being dragged follows the pointer, and the
    /// keys typed go to the field being edited. `origin` is where the scene's own units start on the screen.
    fn pre_input(&mut self, input: &Input, origin: Vec2, actions: &mut Vec<Action>) {
        // A slider being dragged follows the pointer until the button goes up.
        if let Some((id, track, min, max, step, last)) = self.drag.clone() {
            if input.held {
                if let Some(pointer) = input.pointer {
                    let value = slider_value(pointer.x - origin.x, track, min, max, step);
                    if (value - last).abs() > f32::EPSILON {
                        actions.push(Action::EventValue(id.clone(), value));
                        self.drag = Some((id, track, min, max, step, value));
                    }
                }
            } else {
                self.drag = None;
            }
        }

        // A square being dragged follows the pointer until the button goes up.
        if let Some((across, down, area, last)) = self.square.clone() {
            if input.held {
                if let Some(pointer) = input.pointer {
                    let now = [((pointer.x - origin.x - area.x) / area.w).clamp(0.0, 1.0), ((pointer.y - origin.y - area.y) / area.h).clamp(0.0, 1.0)];
                    if now != last {
                        actions.push(Action::EventValue(across.clone(), now[0]));
                        actions.push(Action::EventValue(down.clone(), now[1]));
                        self.square = Some((across, down, area, now));
                    }
                }
            } else {
                self.square = None;
            }
        }

        // Keys typed into the focused field.
        if let Some((id, text)) = self.field.as_mut() {
            let typed = input.typed;
            let before = text.clone();
            for _ in 0..typed.backspaces {
                text.pop();
            }
            for c in &typed.chars[..usize::from(typed.len)] {
                if text.chars().count() < MAX_FIELD_CHARS {
                    text.push(*c);
                }
            }
            if typed.submit || typed.cancel {
                actions.extend(text_action(id.clone(), text.clone(), true));
                self.field = None;
            } else if *text != before {
                actions.extend(text_action(id.clone(), text.clone(), false));
            }
        }
    }

    /// The part of a frame that comes after the scene is built: the press and release on its controls, the field and
    /// slider they start, and the actions a click sends.
    fn post_input(&mut self, scene: &Scene, input: &Input, origin: Vec2, actions: &mut Vec<Action>) {
        let was_pressed = self.pressed;
        let click = self.pointer(&scene, &input);
        // A press anywhere but the field ends typing in it, and a press on a field starts it.
        if input.pressed {
            let on_field = match self.down {
                Some(Hit::Act(n)) => match self.acts.get(n) {
                    Some(Act::Field { id, text }) => Some((id.clone(), text.clone())),
                    _ => None,
                },
                _ => None,
            };
            match (on_field, self.field.take()) {
                (Some((id, text)), previous) => {
                    if let Some((old_id, old_text)) = previous.filter(|(old, _)| *old != id) {
                        actions.extend(text_action(old_id, old_text, true));
                    }
                    let keep = self.field_text(&id).unwrap_or(if id.starts_with(NUM_PREFIX) { String::new() } else { text });
                    self.field = Some((id, keep));
                }
                (None, Some((old_id, old_text))) => actions.extend(text_action(old_id, old_text, true)),
                (None, None) => {}
            }
        }
        // A press on a square starts a drag at once.
        if input.pressed {
            if let Some(Hit::Act(n)) = self.down {
                if let Some(Act::Square { across, down, area }) = self.acts.get(n).cloned() {
                    if let Some(pointer) = input.pointer {
                        let now = [((pointer.x - origin.x - area.x) / area.w).clamp(0.0, 1.0), ((pointer.y - origin.y - area.y) / area.h).clamp(0.0, 1.0)];
                        actions.push(Action::EventValue(across.clone(), now[0]));
                        actions.push(Action::EventValue(down.clone(), now[1]));
                        self.square = Some((across, down, area, now));
                    }
                }
            }
        }
        // A press on a slider starts a drag at once.
        if input.pressed {
            if let Some(Hit::Act(n)) = self.down {
                if let Some(Act::Slider { id, track, min, max, step }) = self.acts.get(n).cloned() {
                    if let Some(pointer) = input.pointer {
                        let value = slider_value(pointer.x - origin.x, track, min, max, step);
                        actions.push(Action::EventValue(id.clone(), value));
                        self.drag = Some((id, track, min, max, step, value));
                    }
                }
            }
        }
        let _ = was_pressed;
        if let Some(up) = click {
            let routed = self.route(up);
            actions.extend(match up {
                _ if routed.is_some() => routed.unwrap_or_default(),
                Hit::Act(n) => match self.acts.get(n).cloned() {
                    Some(Act::Toggle { id, on }) => vec![Action::EventValue(id, if on { 0.0 } else { 1.0 })],
                    Some(Act::Press(id)) => {
                        let menu = self.card_menu.take();
                        self.row_menu = None;
                        match self.local_press(&id, menu.as_ref()) {
                            Some(actions) => actions,
                            None => vec![Action::Event(id)],
                        }
                    }
                    Some(Act::RowMenu(menu)) => {
                        self.row_menu = Some(menu);
                        self.card_menu = None;
                        Vec::new()
                    }
                    Some(Act::CardMenu(menu)) => {
                        self.card_menu = Some(menu);
                        self.row_menu = None;
                        Vec::new()
                    }
                    Some(Act::Dismiss) => {
                        self.row_menu = None;
                        self.card_menu = None;
                        Vec::new()
                    }
                    _ => Vec::new(),
                },
                other => mods_click(other, &[], &[], &[]),
            });
        }
        // A right click on a row opens its menu where the pointer is.
        if input.secondary && self.row_menu.is_none() {
            if let Some(at) = input.pointer.map(|p| Vec2::new(p.x - origin.x, p.y - origin.y)) {
                if let Some(i) = self.row_rects.iter().position(|r| r.contains(at)) {
                    self.row_menu = Some(RowMenu { at: Vec2::new(at.x + px(22.0), at.y), ..self.rows[i].clone() });
                }
            }
        }
    }

    /// The Profiles page's presses that only change the page: a tab, renaming a card, and the ones that go to the
    /// Config page (the codes). None for the rest, which are events for the settings.
    fn local_press(&mut self, id: &str, menu: Option<&CardMenu>) -> Option<Vec<Action>> {
        if let Some(tab) = id.strip_prefix("prof_tab_").and_then(|n| n.parse::<usize>().ok()) {
            self.prof_tab = tab.min(1);
            return Some(Vec::new());
        }
        if let Some(rest) = id.strip_prefix("jump_") {
            // A match of the option search: open its page and glow on its row.
            let (tab, row) = rest.split_once(':')?;
            let tab: usize = tab.parse().ok()?;
            self.jump = Some((row.to_owned(), 0.0));
            self.jump_scrolled = false;
            self.virt = None;
            return Some(vec![Action::Event(format!("tab_{tab}"))]);
        }
        match id {
            "prof_to_codes" => {
                self.virt = None;
                Some(vec![Action::Event("tab_7".to_owned())])
            }
            _ if id.starts_with("prof_share_") => {
                self.virt = None;
                Some(vec![Action::Event(id.to_owned()), Action::Event("tab_7".to_owned())])
            }
            _ if id.starts_with("prof_rename_go_") => {
                let slot = id["prof_rename_go_".len()..].parse::<usize>().ok()?;
                let name = menu.map(|menu| menu.name.clone()).unwrap_or_default();
                self.renaming = Some(slot);
                self.field = Some((format!("prof_rename_{slot}"), name));
                Some(Vec::new())
            }
            _ => None,
        }
    }

    /// The text typed so far into field `id`, if it is the one being edited.
    fn field_text(&self, id: &str) -> Option<String> {
        self.field.as_ref().filter(|(f, _)| f == id).map(|(_, t)| t.clone())
    }

    /// The Themes page: a card for each look of the menu, drawn as a small copy of the window in that look, with the
    /// one in use outlined. Returns the y below the cards.
    fn draw_themes(&mut self, d: &mut Painter, view: Rect, top: f32, light_on: bool) -> f32 {
        let (w, h) = (px(168.0), px(108.0));
        let gap = px(space::L);
        for (n, (name, light)) in [("Vantage Dark", false), ("Vantage Light", true)].into_iter().enumerate() {
            let look = if light { Palette::light() } else { Palette::dark() };
            let card = Rect::new(view.x + n as f32 * (w + gap), top, w, h);
            let chosen = light == light_on;
            let id = self.acts.len();
            // Choosing a look sends the menu's light switch the state that look needs.
            self.acts.push(Act::Toggle { id: "menu_light".to_owned(), on: !light });
            let hit = Hit::Act(id);
            // The glass is drawn over a plain base so every look reads the same on the page.
            let base = if light { [0.93, 0.93, 0.98, 1.0] } else { [0.05, 0.05, 0.08, 1.0] };
            let radius = Radii::all(px(RADII.sm));
            d.rect(card, base, radius);
            d.rect(card, look.panel, radius);
            // The sidebar strip with its rows, and the title bar.
            let side = Rect::new(card.x + px(8.0), card.y + px(8.0), card.w * 0.26, card.h - px(16.0));
            d.rect(Rect::new(side.x, side.y, side.w, px(5.0)), look.accent, Radii::all(px(2.0)));
            for row in 0..5 {
                let ink = if row == 1 { look.accent } else { look.dim };
                d.rect(Rect::new(side.x, side.y + px(12.0) + row as f32 * px(11.0), side.w, px(7.0)), ink, Radii::all(px(2.0)));
            }
            let pane = Rect::new(side.right() + px(8.0), card.y + px(8.0), card.right() - side.right() - px(16.0), card.h - px(16.0));
            d.rect(Rect::new(pane.x, pane.y, pane.w * 0.45, px(5.0)), look.highlight, Radii::all(px(2.0)));
            for row in 0..4 {
                let line = Rect::new(pane.x, pane.y + px(14.0) + row as f32 * px(20.0), pane.w, px(15.0));
                d.rect(line, look.raised, Radii::all(px(3.0)));
                d.rect(Rect::new(line.right() - px(22.0), line.y + px(4.0), px(16.0), px(7.0)), look.accent, Radii::all(px(3.5)));
                d.rect(Rect::new(line.x + px(4.0), line.y + px(5.0), line.w * 0.35, px(5.0)), look.text, Radii::all(px(2.0)));
            }
            let outline = if chosen { d.p.accent } else { d.hot(hit, d.veil(0.12), d.veil(0.35)) };
            d.ring(card, radius, if chosen { 1.6 } else { 0.5 }, outline);
            d.line(Rect::new(card.x, card.bottom() + px(4.0), card.w, px(20.0)), name, px(text::SMALL.size), d.p.text, Align::Centre);
            d.region(hit, card);
        }
        top + h + px(40.0)
    }

    fn build_page(&mut self, settings: &Settings, state: &PanelState, tab: usize, page: &menu_v2::PageView<'_>, input: Input) -> Scene {
        let light = settings.menu_light;
        let p = self.solid(if light { Palette::light() } else { Palette::dark() });
        let mut d = Painter { scene: Scene::new(), origin: self.window_place(input.viewport), p, hover: self.hover, lit_amounts: self.lit_amounts(), zoom: self.zoom(), light };
        d.scene.push(Primitive::PushOpacity(self.open.value()));
        // An element page is titled with the element, by Vantage, with its Style and Layout pages as sub-tabs.
        let sub_tabs = matches!(tab, 1 | 2) && self.virt.is_none();
        let title = if sub_tabs && !page.element.is_empty() { page.element } else { page.title };
        let pane = self.shell(&mut d, title, tab, "Search options...", state.option_query());
        // The overlays ease in when they appear and are at rest when they are not there.
        for (i, present) in [page.picker.is_some(), page.popup.is_some(), self.row_menu.is_some() || self.card_menu.is_some()].into_iter().enumerate() {
            if present && self.prefs.animations {
                self.pop[i].set_target(1.0);
                self.pop[i].step(input.dt);
            } else {
                self.pop[i].snap(if present { 1.0 } else { 0.0 });
            }
        }
        self.acts.clear();
        self.rows.clear();
        self.row_rects.clear();
        self.pointer_local = input.pointer.map(|p| Vec2::new(p.x - d.origin.x, p.y - d.origin.y));
        self.binding = state.binding_id();
        // The page of a mod, an element or an effect says who made it, after its title.
        let effect_page = self.virt.is_some_and(|n| (menu_v2::EFFECT_PAGE..menu_v2::EFFECT_PAGE + menu_v2::EFFECT_CARDS.len()).contains(&n));
        if sub_tabs || effect_page || (self.virt.is_none() && menu_v2::mod_of_tab(tab).is_some()) {
            let title_w = title_em(title) * px(text::HEADING.size);
            d.line(Rect::new(pane[0] + px(space::XXL) + title_w + px(10.0), px(space::XL), px(120.0), px(28.0)), "by Vantage", px(text::CAPTION.size), p.muted, Align::Start);
        }
        let pane = if sub_tabs {
            let chip_h = px(28.0);
            let mut x = pane[0];
            for (target, name, glyph) in [(2, "Style", Art::Paintbrush), (1, "Layout", Art::Hud)] {
                let cw = name.chars().count() as f32 * px(text::LABEL.size) * 0.62 * 0.84 + px(46.0);
                let r = Rect::new(x, pane[1], cw, chip_h);
                let hit = Hit::Nav(target);
                let on = tab == target;
                d.rect(r, if on { p.accent } else { d.hot(hit, p.raised, p.dim) }, Radii::all(px(RADII.xs)));
                if !on {
                    d.ring(r, Radii::all(px(RADII.xs)), 0.3, d.veil(0.10));
                }
                let ink = if on { p.on_accent } else { p.text };
                let label_w = name.chars().count() as f32 * px(text::LABEL.size) * 0.62 * 0.92;
                let group = px(18.0) + px(6.0) + label_w;
                let gx = r.x + (r.w - group) / 2.0;
                d.glyph(Rect::new(gx, r.y, px(18.0), r.h), glyph, px(17.0), ink);
                d.line(Rect::new(gx + px(24.0), r.y, label_w + px(12.0), r.h), name, px(text::LABEL.size), ink, Align::Start);
                d.region(hit, r);
                x += cw + px(space::XS);
            }
            [pane[0], pane[1] + chip_h + px(space::L), pane[2], pane[3] - chip_h - px(space::L)]
        } else {
            pane
        };

        // A split page's tabs, as chips under its title.
        let pane = if page.tabs.is_empty() {
            pane
        } else {
            let chip_h = px(28.0);
            let mut x = pane[0];
            for (i, name) in page.tabs.iter().enumerate() {
                let cw = name.chars().count() as f32 * px(text::LABEL.size) * 0.62 * 0.92 + px(28.0);
                let r = Rect::new(x, pane[1], cw, chip_h);
                let n = self.acts.len();
                self.acts.push(Act::Press(format!("ptab_{i}")));
                let hit = Hit::Act(n);
                let on = page.tab == i;
                d.rect(r, if on { p.accent } else { d.hot(hit, p.raised, p.dim) }, Radii::all(px(RADII.xs)));
                if !on {
                    d.ring(r, Radii::all(px(RADII.xs)), 0.3, d.veil(0.10));
                }
                d.line(r, name, px(text::LABEL.size), if on { p.on_accent } else { p.text }, Align::Centre);
                d.region(hit, r);
                x += cw + px(space::XS);
            }
            [pane[0], pane[1] + chip_h + px(space::L), pane[2], pane[3] - chip_h - px(space::L)]
        };

        // The Crosshair page has a preview card beside its rows.
        let side = if tab == 5 { px(160.0) + px(space::L) } else { 0.0 };
        if tab == 5 {
            self.preview_card(&mut d, Rect::new(pane[0] + pane[2] - px(160.0), pane[1], px(160.0), px(160.0)), crate::menu_v2::crosshair_shapes(settings));
        }
        let view = Rect::new(pane[0], pane[1], pane[2] - side, pane[3]);
        let clip = d.at(Rect::new(pane[0], pane[1], pane[2], pane[3]));
        d.scene.push(Primitive::PushClip { rect: clip, radii: Radii::default() });
        let scroll = self.scroll.value();
        let mut y = view.y - scroll;
        let gap = px(space::S);
        let profiles = self.virt == Some(menu_v2::PROFILES);
        let themes = self.virt == Some(menu_v2::THEMES) || profiles;
        if self.virt == Some(menu_v2::THEMES) {
            y = self.draw_themes(&mut d, view, y, settings.menu_light);
        }
        if profiles {
            y = self.draw_profiles(&mut d, settings, state, view, y);
        }
        for group in page.groups.iter().filter(|_| !themes) {
            // The heading collapses its section.
            let heading = Rect::new(view.x, y, view.w, px(24.0));
            let slug = vantage_ui::options::group_id(group.title);
            let n = self.acts.len();
            self.acts.push(Act::Press(slug));
            let hit = Hit::Act(n);
            d.line(Rect::new(heading.x + px(space::S), heading.y, heading.w - px(40.0), heading.h), &group.title.to_uppercase(), px(text::CAPTION.size), d.hot(hit, p.muted, p.text), Align::Start);
            d.line(Rect::new(heading.right() - px(28.0), heading.y, px(20.0), heading.h), if group.collapsed { ">" } else { "v" }, px(text::CAPTION.size), p.muted, Align::Centre);
            d.region(hit, heading);
            y += heading.h + gap;
            // A section opens and shuts with a slide: its rows fade and the ones below move up or down with it.
            let amount = self.section_amount(format!("{tab}:{}", vantage_ui::options::group_id(group.title)), !group.collapsed, input.dt);
            if amount <= 0.004 {
                continue;
            }
            let row_h = |opt: &Opt<'_>| if matches!(opt.kind, Kind::Info) { px(30.0) } else if opt.help.is_some() { px(48.0) } else { px(40.0) };
            let total: f32 = group.options.iter().map(|opt| row_h(opt) + gap).sum();
            let (start, sliding) = (y, amount < 0.996);
            if sliding {
                let clip = d.at(Rect::new(view.x, start, view.w, total * amount));
                d.scene.push(Primitive::PushClip { rect: clip, radii: Radii::default() });
                d.scene.push(Primitive::PushOpacity(amount));
            }
            for opt in group.options {
                let h = row_h(opt);
                let row = Rect::new(view.x, y, view.w, h);
                // The option a search jumped to is scrolled to once, and glows while it fades.
                let glow = match &self.jump {
                    Some((id, age)) if *id == opt.id.strip_prefix("choose_").unwrap_or(opt.id) => Some((1.0 - age / JUMP_SECONDS).clamp(0.0, 1.0)),
                    _ => None,
                };
                if glow.is_some() && !self.jump_scrolled {
                    self.jump_scrolled = true;
                    self.scroll_target = (y + scroll - view.y - px(90.0)).max(0.0);
                }
                if row.bottom() >= view.y && row.y <= view.bottom() {
                    self.draw_row(&mut d, opt, row, input.dt, menu_v2::display(settings, state, opt.id) == menu_v2::Display::Shown);
                    if let Some(glow) = glow {
                        d.ring(row, Radii::all(px(RADII.sm)), 2.2, [p.accent[0], p.accent[1], p.accent[2], glow]);
                    }
                }
                y += h + gap;
            }
            if sliding {
                d.scene.push(Primitive::PopOpacity);
                d.scene.push(Primitive::PopClip);
            }
            y = start + total * amount + px(space::M) * amount;
        }
        self.content = y + scroll - view.y;
        self.view = view.h;
        d.scene.push(Primitive::PopClip);
        self.bar = d.scrollbar(view, self.content, scroll);

        // The open choice's list over everything.
        if let Some(popup) = page.popup {
            self.draw_popup(&mut d, popup);
        }
        if let Some(picker) = page.picker {
            self.draw_picker(&mut d, picker);
        }
        self.draw_row_menu(&mut d);
        self.draw_card_menu(&mut d);
        self.overlay(&mut d);
        d.scene.push(Primitive::PopOpacity);
        d.scene
    }

    /// The open choice's list: the page dimmed, and a card of its values to pick from.
    fn draw_popup(&mut self, d: &mut Painter, popup: &vantage_ui::options::Popup<'_>) {
        let p = d.p;
        let [w, h] = window_px();
        let dim = self.acts.len();
        self.acts.push(Act::Press("pick_close".to_owned()));
        d.rect(Rect::new(0.0, 0.0, w, h), [0.0, 0.0, 0.0, 0.55 * self.pop[1].value().clamp(0.0, 1.0)], Radii::all(px(RADII.lg)));
        d.region(Hit::Act(dim), Rect::new(0.0, 0.0, w, h));
        // The list pops in: it fades up and grows from a little smaller.
        let (t, base_zoom) = (self.pop[1].value().clamp(0.0, 1.0), d.zoom);
        d.scene.push(Primitive::PushOpacity(t));
        d.zoom = base_zoom * (0.94 + 0.06 * t);
        let rows = popup.options.len() as f32;
        let card_w = px(220.0);
        let card_h = (px(44.0) + rows * px(28.0) + px(space::M)).min(h - px(space::XXL));
        let card = Rect::new((w - card_w) / 2.0, (h - card_h) / 2.0, card_w, card_h);
        d.rect(card, p.raised, Radii::all(px(RADII.md)));
        d.line(Rect::new(card.x + px(space::XL), card.y, card.w, px(44.0)), popup.title, px(text::HEADING.size), p.highlight, Align::Start);
        for (i, name) in popup.options.iter().enumerate() {
            let r = Rect::new(card.x + px(space::M), card.y + px(44.0) + i as f32 * px(28.0), card.w - px(space::M * 2.0), px(26.0));
            if r.bottom() > card.bottom() {
                break;
            }
            let n = self.acts.len();
            self.acts.push(Act::Press(format!("pick_{i}")));
            let on = i == popup.selected;
            let hit = Hit::Act(n);
            d.rect(r, if on { p.accent } else { d.hot(hit, [0.0; 4], p.dim) }, Radii::all(px(RADII.xs)));
            d.line(Rect::new(r.x + px(space::M), r.y, r.w, r.h), name, px(text::SMALL.size), if on { p.on_accent } else { p.text }, Align::Start);
            d.region(hit, r);
        }
        d.zoom = base_zoom;
        d.scene.push(Primitive::PopOpacity);
    }

    /// The crosshair preview: a card with a dark box and the crosshair's shapes in it.
    fn preview_card(&mut self, d: &mut Painter, card: Rect, shapes: Vec<crate::menu_v2::PreviewShape>) {
        let p = d.p;
        d.rect(card, p.raised, Radii::all(px(RADII.md)));
        d.text(Rect::new(card.x + px(space::L), card.y + px(space::M), card.w, px(text::SMALL.size) * 1.5), "Preview", px(text::SMALL.size), p.muted, Align::Start);
        let side = px(crate::menu_v2::PREVIEW_BOX);
        let boxr = Rect::new(card.x + (card.w - side) / 2.0, card.y + px(36.0), side, side);
        d.rect(boxr, [0.0, 0.0, 0.0, 0.35], Radii::all(px(RADII.xs)));
        d.preview_shapes(boxr.x, boxr.y, 1.0, &shapes);
    }

    /// One option as a row card: its name and help on the left, its control on the right.
    fn draw_row(&mut self, d: &mut Painter, opt: &Opt<'_>, row: Rect, dt: f32, enabled: bool) {
        let (acts_before, regions_before, rows_before) = (self.acts.len(), d.scene.regions.len(), self.rows.len());
        let p = d.p;
        // A note is plain text on the page; every other row is a card.
        if !matches!(opt.kind, Kind::Info) {
            d.rect(row, p.raised, Radii::all(px(RADII.sm)));
        }
        let real = opt.id.strip_prefix("choose_").unwrap_or(opt.id).to_owned();
        // Every row has a menu of actions, opened by its dots (shown under the pointer) or a right click.
        let menu = RowMenu { id: real.clone(), key: matches!(opt.kind, Kind::Keybind { .. }), changed: opt.changed, at: Vec2::default() };
        let menu_on = !matches!(opt.kind, Kind::Info | Kind::Button { .. });
        let mut right = row.right() - px(space::L);
        if menu_on {
            let dots = Rect::new(right - px(22.0), row.y + (row.h - px(22.0)) / 2.0, px(22.0), px(22.0));
            let under = (self.prefs.more_actions && self.pointer_local.is_some_and(|p| row.contains(p))) || self.row_menu.as_ref().is_some_and(|m| m.id == real);
            let n = self.acts.len();
            self.acts.push(Act::RowMenu(RowMenu { at: Vec2::new(dots.x, dots.bottom()), ..menu.clone() }));
            let hit = Hit::Act(n);
            if under {
                d.glyph(dots, Art::DotsVertical, px(18.0), d.hot(hit, p.muted, p.text));
            }
            d.region(hit, dots);
            self.rows.push(menu);
            self.row_rects.push(row);
            right = dots.x - px(space::S);
        }
        let mid = row.y + row.h / 2.0;
        let mut control_left = right;
        match opt.kind {
            Kind::Toggle { on } => {
                let (tw, th) = (px(40.0), px(22.0));
                let track = Rect::new(right - tw, mid - th / 2.0, tw, th);
                let spring = self.knobs.entry(opt.id.to_owned()).or_insert_with(|| Spring::new(if on { 1.0 } else { 0.0 }, 26.0));
                spring.set_target(if on { 1.0 } else { 0.0 });
                spring.step(dt);
                let t = spring.value();
                let fill = color(p.dim).mix(color(p.accent), t);
                let track_rect = d.at(track);
                d.scene.push(Primitive::Rect { rect: track_rect, fill: Fill::Solid(fill), radii: Radii::all(th / 2.0), border: None, shadow: None });
                let knob = px(16.0);
                d.rect(Rect::new(track.x + px(3.0) + (tw - knob - px(6.0)) * t, mid - knob / 2.0, knob, knob), p.highlight, Radii::all(knob / 2.0));
                d.line(Rect::new(track.x - px(34.0), row.y, px(30.0), row.h), if on { "On" } else { "Off" }, px(text::CAPTION.size), p.muted, Align::End);
                control_left = track.x - px(40.0);
                let n = self.acts.len();
                self.acts.push(Act::Toggle { id: opt.id.to_owned(), on });
                d.region(Hit::Act(n), Rect::new(track.x - px(36.0), row.y, tw + px(36.0), row.h));
            }
            Kind::Slider { value, min, max, step } => {
                let box_w = px(46.0);
                let value_box = Rect::new(right - box_w, mid - px(12.0), box_w, px(24.0));
                // The number is a field: a press types a new value, and Enter sets it (the slider clamps it).
                let field_id = format!("{NUM_PREFIX}{}", opt.id);
                let at = self.acts.len();
                self.acts.push(Act::Field { id: field_id.clone(), text: String::new() });
                let hit = Hit::Act(at);
                let typing = self.field.as_ref().filter(|(id, _)| *id == field_id).map(|(_, t)| t.clone());
                d.rect(value_box, if typing.is_some() { p.dim } else { d.hot(hit, p.field, p.dim) }, Radii::all(px(RADII.xs)));
                if let Some(text) = &typing {
                    d.ring(value_box, Radii::all(px(RADII.xs)), 1.0, p.accent);
                    let caret = (self.clock * 2.0) as u32 % 2 == 0;
                    d.line(value_box, &if caret { format!("{text}|") } else { text.clone() }, px(text::SMALL.size), p.text, Align::Centre);
                } else {
                    d.line(value_box, &number(value, step), px(text::SMALL.size), p.text, Align::Centre);
                }
                d.region(hit, value_box);
                let track = Rect::new(value_box.x - px(space::M) - px(150.0), mid - px(2.0), px(150.0), px(4.0));
                let t = if max > min { ((value - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
                d.rect(track, p.dim, Radii::all(px(2.0)));
                d.rect(Rect::new(track.x, track.y, track.w * t, track.h), p.accent, Radii::all(px(2.0)));
                let knob = px(12.0);
                d.rect(Rect::new(track.x + track.w * t - knob / 2.0, mid - knob / 2.0, knob, knob), p.highlight, Radii::all(knob / 2.0));
                control_left = track.x;
                let n = self.acts.len();
                let hit_track = Rect::new(track.x - px(6.0), row.y, track.w + px(12.0), row.h);
                self.acts.push(Act::Slider { id: opt.id.to_owned(), track, min, max, step });
                d.region(Hit::Act(n), hit_track);
            }
            Kind::Choice { options, selected } => {
                let pill = Rect::new(right - px(120.0), mid - px(12.0), px(120.0), px(24.0));
                let n = self.acts.len();
                self.acts.push(Act::Press(opt.id.to_owned()));
                let hit = Hit::Act(n);
                d.rect(pill, d.hot(hit, p.field, p.dim), Radii::all(px(RADII.xs)));
                d.line(Rect::new(pill.x + px(space::M), pill.y, pill.w - px(space::XL), pill.h), options.get(selected).copied().unwrap_or(""), px(text::SMALL.size), p.text, Align::Start);
                d.line(Rect::new(pill.right() - px(20.0), pill.y, px(16.0), pill.h), "v", px(text::CAPTION.size), p.muted, Align::Centre);
                d.region(hit, pill);
                control_left = pill.x;
            }
            Kind::Keybind { key } => {
                let shown = crate::config::bind_text(key);
                let width = (shown.chars().count() as f32 * px(text::SMALL.size) * 0.6 + px(24.0)).max(px(90.0));
                let pill = Rect::new(right - width, mid - px(12.0), width, px(24.0));
                let n = self.acts.len();
                self.acts.push(Act::Press(opt.id.to_owned()));
                let hit = Hit::Act(n);
                let waiting = self.binding == Some(opt.id);
                d.rect(pill, if waiting { p.accent } else { d.hot(hit, p.field, p.dim) }, Radii::all(px(RADII.xs)));
                d.line(pill, if waiting { "Press a key..." } else { shown.as_str() }, px(text::SMALL.size), if waiting { p.on_accent } else { p.text }, Align::Centre);
                d.region(hit, pill);
                control_left = pill.x;
            }
            Kind::Button { label } => {
                let w = (label.chars().count() as f32 * px(text::SMALL.size) * 0.62 + px(28.0)).max(px(70.0));
                let pill = Rect::new(right - w, mid - px(12.0), w, px(24.0));
                let n = self.acts.len();
                self.acts.push(Act::Press(opt.id.to_owned()));
                let hit = Hit::Act(n);
                d.rect(pill, d.hot(hit, p.accent, color_up(p.accent)), Radii::all(px(RADII.xs)));
                d.line(pill, label, px(text::SMALL.size), p.on_accent, Align::Centre);
                d.region(hit, pill);
                control_left = pill.x;
            }
            Kind::Text { value } => {
                let w = px(170.0);
                let pill = Rect::new(right - w, mid - px(12.0), w, px(24.0));
                let n = self.acts.len();
                self.acts.push(Act::Field { id: opt.id.to_owned(), text: value.to_owned() });
                let hit = Hit::Act(n);
                let editing = self.field.as_ref().filter(|(id, _)| id == opt.id).map(|(_, t)| t.clone());
                d.rect(pill, if editing.is_some() { p.dim } else { d.hot(hit, p.field, p.dim) }, Radii::all(px(RADII.xs)));
                if editing.is_some() {
                    d.ring(pill, Radii::all(px(RADII.xs)), 1.0, p.accent);
                }
                let shown = editing.as_deref().unwrap_or(value);
                // The end of a long value stays in view while typing.
                let max_chars = ((pill.w - px(space::XL)) / (px(text::SMALL.size) * 0.55)) as usize;
                let count = shown.chars().count();
                let tail: String = shown.chars().skip(count.saturating_sub(max_chars.max(4))).collect();
                let caret = editing.is_some() && (self.clock * 2.0) as u32 % 2 == 0;
                let line = if caret { format!("{tail}|") } else { tail };
                d.line(Rect::new(pill.x + px(space::M), pill.y, pill.w - px(space::M), pill.h), &line, px(text::SMALL.size), p.text, Align::Start);
                d.region(hit, pill);
                control_left = pill.x;
            }
            Kind::Info => {}
        }
        if opt.changed && !matches!(opt.kind, Kind::Info) {
            let reset = Rect::new(control_left - px(52.0), row.y, px(46.0), row.h);
            let n = self.acts.len();
            self.acts.push(Act::Press(format!("{real}_reset")));
            let hit = Hit::Act(n);
            d.line(reset, "Reset", px(text::CAPTION.size), d.hot(hit, p.muted, p.text), Align::Centre);
            d.region(hit, reset);
            control_left = reset.x;
        }
        // The name and its help take the room the control leaves, so a long one never runs under it.
        let name_h = px(text::LABEL.size) * 1.5;
        let room = (control_left - row.x - px(space::L) - px(space::M)).max(px(60.0));
        if let Some(help) = opt.help {
            d.text(Rect::new(row.x + px(space::L), row.y + px(6.0), room, name_h), opt.label, px(text::LABEL.size), p.text, Align::Start);
            d.text(Rect::new(row.x + px(space::L), row.y + px(6.0) + name_h, room, px(text::CAPTION.size) * 1.5), help, px(text::CAPTION.size), p.muted, Align::Start);
        } else {
            d.line(Rect::new(row.x + px(space::L), row.y, room, row.h), opt.label, px(text::LABEL.size), p.text, Align::Start);
        }
        // A row that cannot be used is dimmed and takes no press.
        if !enabled {
            d.rect(row, [p.panel[0], p.panel[1], p.panel[2], 0.55], Radii::all(px(RADII.sm)));
            self.acts.truncate(acts_before);
            d.scene.regions.truncate(regions_before);
            self.rows.truncate(rows_before);
            self.row_rects.truncate(rows_before);
        }
    }
}

/// What a click on `hit` of the Mods page, or of the shell, asks for.
fn mods_click(hit: Hit, cards: &[vantage_ui::mods::Card<'_>], order: &[usize], chips: &[(&str, usize)]) -> Vec<Action> {
    let card = |n: usize| order.get(n).and_then(|i| cards.get(*i));
    let one = |id: String| vec![Action::Event(id)];
    match hit {
        Hit::Card(n) => card(n).map(|c| one(c.open.to_owned())).unwrap_or_default(),
        Hit::Switch(n) => card(n).map(|c| vec![Action::EventValue(c.id.to_owned(), if c.on { 0.0 } else { 1.0 })]).unwrap_or_default(),
        Hit::Star(n) => card(n).map(|c| one(format!("fav_{}", c.id))).unwrap_or_default(),
        Hit::Hide(n) => card(n).map(|c| one(format!("hide_{}", c.id))).unwrap_or_default(),
        Hit::Chip(n) => chips.get(n).map(|(_, number)| one(format!("flt_{number}"))).unwrap_or_default(),
        Hit::Sort(n) => one(format!("sort_{n}")),
        Hit::Nav(tab) => one(format!("tab_{tab}")),
        Hit::Back => one("back".to_owned()),
        Hit::Close => vec![Action::Close],
        Hit::Act(_) | Hit::Bell => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glow_follows_the_card_under_the_pointer_in_any_order() {
        // Sorted or moved, the third place shows card 7: that card lights, not card 2.
        let order = [4, 0, 7, 2];
        for hit in [Hit::Card(2), Hit::Switch(2), Hit::Star(2), Hit::Hide(2)] {
            assert_eq!(hovered_card(Some(hit), &order), Some(7));
        }
        assert_eq!(hovered_card(Some(Hit::Card(9)), &order), None);
        assert_eq!(hovered_card(Some(Hit::Close), &order), None);
        assert_eq!(hovered_card(None, &order), None);
    }

    fn input(pointer: Option<Vec2>) -> Input {
        Input { pointer, viewport: [560.0, 360.0], dt: 0.016, ..Input::default() }
    }

    #[test]
    fn a_frame_draws_the_window_the_cards_and_their_regions() {
        let settings = Settings::default();
        let state = PanelState::default();
        let mut menu = GuiMenu::default();
        let (scene, actions) = menu.frame(&settings, &state, input(None));
        assert!(actions.is_empty());
        assert!(scene.primitives.len() > 100, "{} primitives", scene.primitives.len());
        assert!(scene.regions.iter().any(|r| matches!(Hit::from_id(r.id), Some(Hit::Card(0)))));
        assert!(scene.regions.iter().any(|r| matches!(Hit::from_id(r.id), Some(Hit::Close))));
    }

    #[test]
    fn a_click_on_a_cards_bar_switches_that_mod() {
        let settings = Settings::default();
        let state = PanelState::default();
        let mut menu = GuiMenu::default();
        let (scene, _) = menu.frame(&settings, &state, input(None));
        let region = scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(Hit::Switch(0))).unwrap().rect;
        let at = Some(Vec2::new(region.x + 4.0, region.y + 4.0));
        menu.frame(&settings, &state, Input { pressed: true, held: true, ..input(at) });
        let (_, actions) = menu.frame(&settings, &state, input(at));
        let id = crate::menu_controls::MODS[0].0.to_owned();
        // The first mod starts on, so the click sends it the new state: off.
        assert_eq!(actions, vec![Action::EventValue(id, 0.0)]);
    }

    #[test]
    fn a_click_on_the_bar_of_a_mod_that_is_on_turns_it_off() {
        let (cards_on, order) = {
            let settings = Settings::default();
            let state = PanelState::default();
            let (cards, order, ..) = menu_v2::grid(&settings, &state);
            let on = cards.iter().position(|c| c.on).expect("a mod starts on");
            (on, order.iter().position(|i| *i == on).expect("shown"))
        };
        let settings = Settings::default();
        let state = PanelState::default();
        let (cards, _, chips, ..) = menu_v2::grid(&settings, &state);
        let order: Vec<usize> = (0..cards.len()).collect();
        let actions = mods_click(Hit::Switch(cards_on), &cards, &order, &chips);
        let _ = order;
        assert_eq!(actions, vec![Action::EventValue(cards[cards_on].id.to_owned(), 0.0)]);
    }

    #[test]
    fn releasing_off_the_pressed_control_does_nothing() {
        let settings = Settings::default();
        let state = PanelState::default();
        let mut menu = GuiMenu::default();
        let (scene, _) = menu.frame(&settings, &state, input(None));
        let region = scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(Hit::Close)).unwrap().rect;
        let on = Some(Vec2::new(region.x + 2.0, region.y + 2.0));
        menu.frame(&settings, &state, Input { pressed: true, held: true, ..input(on) });
        let (_, actions) = menu.frame(&settings, &state, input(Some(Vec2::new(1.0, 1.0))));
        assert!(actions.is_empty());
    }

    #[test]
    fn region_ids_round_trip() {
        for hit in [Hit::Card(3), Hit::Switch(7), Hit::Star(1), Hit::Hide(2), Hit::Chip(4), Hit::Sort(2), Hit::Nav(26), Hit::Close, Hit::Back, Hit::Act(40)] {
            assert_eq!(Hit::from_id(hit.id()), Some(hit));
        }
    }

    #[test]
    fn a_settings_page_draws_rows_and_a_switch_click_sends_its_new_state() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        state.event(&mut settings, "tab_3", 1.0);
        let mut menu = GuiMenu::default();
        let (scene, _) = menu.page_frame(&settings, &state, 3, input(None));
        assert!(scene.primitives.len() > 40);
        let first_toggle = menu.acts.iter().position(|a| matches!(a, Act::Toggle { .. })).expect("a switch");
        let region = scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(Hit::Act(first_toggle))).unwrap().rect;
        let at = Some(Vec2::new(region.x + 4.0, region.y + 4.0));
        menu.page_frame(&settings, &state, 3, Input { pressed: true, held: true, ..input(at) });
        let (_, actions) = menu.page_frame(&settings, &state, 3, input(at));
        assert!(matches!(actions.as_slice(), [Action::EventValue(_, v)] if *v == 1.0 || *v == 0.0), "{actions:?}");
    }

    #[test]
    fn a_rows_dots_or_a_right_click_open_its_menu_and_a_click_outside_closes_it() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        state.event(&mut settings, "tab_3", 1.0);
        let dots_centre = |menu: &mut GuiMenu, scene: &Scene| {
            let n = menu.acts.iter().position(|a| matches!(a, Act::RowMenu(_))).expect("a row with a menu");
            let r = scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(Hit::Act(n))).unwrap().rect;
            Vec2::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
        };
        // The dots open it.
        let mut menu = GuiMenu::default();
        let (scene, _) = menu.page_frame(&settings, &state, 3, input(None));
        let at = Some(dots_centre(&mut menu, &scene));
        menu.page_frame(&settings, &state, 3, Input { pressed: true, held: true, ..input(at) });
        menu.page_frame(&settings, &state, 3, input(at));
        assert!(menu.row_menu.is_some());
        let (scene, _) = menu.page_frame(&settings, &state, 3, input(at));
        assert!(menu.acts.iter().any(|a| matches!(a, Act::Dismiss)), "{:?} {:?}", menu.row_menu, menu.acts.len());
        // A press on the dismissing area closes it and sends nothing.
        let dismiss = menu.acts.iter().position(|a| matches!(a, Act::Dismiss)).unwrap();
        let area = scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(Hit::Act(dismiss))).unwrap().rect;
        let outside = Some(Vec2::new(area.x + 2.0, area.y + 2.0));
        menu.page_frame(&settings, &state, 3, Input { pressed: true, held: true, ..input(outside) });
        let (_, actions) = menu.page_frame(&settings, &state, 3, input(outside));
        assert!(actions.is_empty() && menu.row_menu.is_none());
        // A right click on a row opens it too.
        let mut menu = GuiMenu::default();
        let (scene, _) = menu.page_frame(&settings, &state, 3, input(None));
        let at = Some(dots_centre(&mut menu, &scene));
        menu.page_frame(&settings, &state, 3, Input { secondary: true, ..input(at) });
        assert!(menu.row_menu.is_some());
    }

    #[test]
    fn animations_off_open_the_window_at_once_and_reduced_transparency_makes_it_solid() {
        let mut settings = Settings::default();
        let state = PanelState::default();
        let mut slow = GuiMenu::default();
        slow.page_frame(&settings, &state, 3, input(None));
        assert!(slow.open.value() < 0.9, "the window eases in");
        settings.menu_prefs.animations = false;
        let mut now = GuiMenu::default();
        now.page_frame(&settings, &state, 3, input(None));
        assert!(now.open.value() > 0.99, "the window is open at once");
        let first_fill = |settings: &Settings| {
            let mut menu = GuiMenu::default();
            let (scene, _) = menu.page_frame(settings, &state, 3, input(None));
            scene.primitives.iter().find_map(|p| match p {
                Primitive::Rect { fill: Fill::Solid(c), .. } => Some(c.a),
                _ => None,
            })
        };
        settings.menu_prefs.reduce_transparency = true;
        assert_eq!(first_fill(&settings), Some(1.0));
        settings.menu_prefs.reduce_transparency = false;
        assert!(first_fill(&settings).is_some_and(|a| a < 1.0));
    }

    #[test]
    fn overlays_ease_in_and_appear_at_once_with_animations_off() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        state.event(&mut settings, "tab_10", 1.0);
        state.event(&mut settings, "choose_hit_color", 1.0);
        let mut menu = GuiMenu::default();
        for _ in 0..3 {
            menu.page_frame(&settings, &state, 10, input(None));
        }
        assert!(menu.pop[1].value() < 0.9, "the list is still easing in");
        for _ in 0..200 {
            menu.page_frame(&settings, &state, 10, input(None));
        }
        assert!(menu.pop[1].value() > 0.99, "and then at rest");
        state.event(&mut settings, "pick_close", 1.0);
        menu.page_frame(&settings, &state, 10, input(None));
        assert_eq!(menu.pop[1].value(), 0.0, "gone when it closes");
        settings.menu_prefs.animations = false;
        state.event(&mut settings, "choose_hit_color", 1.0);
        let mut menu = GuiMenu::default();
        menu.page_frame(&settings, &state, 10, input(None));
        assert_eq!(menu.pop[1].value(), 1.0);
    }

    #[test]
    fn a_section_slides_shut_and_open_instead_of_jumping() {
        let mut menu = GuiMenu::default();
        assert_eq!(menu.section_amount("6:general".to_owned(), true, 1.0 / 60.0), 1.0, "a section starts at rest");
        let first = menu.section_amount("6:general".to_owned(), false, 1.0 / 60.0);
        assert!(first > 0.0 && first < 1.0, "shutting takes a few frames: {first}");
        for _ in 0..300 {
            menu.section_amount("6:general".to_owned(), false, 1.0 / 60.0);
        }
        assert!(menu.section_amount("6:general".to_owned(), false, 1.0 / 60.0) < 0.004);
        menu.prefs.animations = false;
        assert_eq!(menu.section_amount("6:general".to_owned(), true, 1.0 / 60.0), 1.0, "at once with animations off");
    }

    #[test]
    fn the_colour_picker_is_drawn_in_the_menu_and_its_square_sets_saturation_and_brightness() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        state.event(&mut settings, "tab_10", 1.0);
        state.event(&mut settings, "choose_hit_color", 1.0);
        state.event(&mut settings, &format!("pick_{}", crate::config::CUSTOM_ROW), 1.0);
        assert!(state.picker_view().is_some());
        let mut menu = GuiMenu::default();
        for _ in 0..120 {
            menu.page_frame(&settings, &state, 10, input(None));
        }
        let (scene, _) = menu.page_frame(&settings, &state, 10, input(None));
        let n = menu.acts.iter().position(|a| matches!(a, Act::Square { .. })).expect("the square");
        let area = scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(Hit::Act(n))).unwrap().rect;
        let mut sent = Vec::new();
        menu.page_frame(&settings, &state, 10, Input { pressed: true, held: true, ..input(Some(Vec2::new(area.x + 0.5, area.bottom() - 0.5))) });
        for _ in 0..2 {
            let (_, actions) = menu.page_frame(&settings, &state, 10, Input { held: true, ..input(Some(Vec2::new(area.right() - 0.5, area.y + 0.5))) });
            sent.extend(actions);
        }
        assert!(sent.iter().any(|a| matches!(a, Action::EventValue(id, v) if id == "pk_x" && *v > 0.95)), "{sent:?}");
        assert!(sent.iter().any(|a| matches!(a, Action::EventValue(id, v) if id == "pk_y" && *v < 0.05)), "{sent:?}");
        assert!(menu.acts.iter().any(|a| matches!(a, Act::Press(id) if id == "ed_ok")) && menu.acts.iter().any(|a| matches!(a, Act::Press(id) if id == "ed_no")));
    }

    #[test]
    fn the_text_colour_picker_offers_chroma_and_the_style_page_no_longer_lists_it() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        state.event(&mut settings, "tab_2", 1.0);
        let page_ids = |settings: &Settings, state: &PanelState| menu_v2::with_page(settings, state, 2, &mut |v| v.groups.iter().flat_map(|g| g.options.iter().map(|o| o.id.to_owned())).collect::<Vec<_>>());
        assert!(!page_ids(&settings, &state).iter().any(|id| id.starts_with("chroma")), "chroma is in the picker");
        state.event(&mut settings, "choose_text_color", 1.0);
        state.event(&mut settings, &format!("pick_{}", crate::config::CUSTOM_ROW), 1.0);
        let mut menu = GuiMenu::default();
        for _ in 0..120 {
            menu.page_frame(&settings, &state, 2, input(None));
        }
        menu.page_frame(&settings, &state, 2, input(None));
        assert!(menu.acts.iter().any(|a| matches!(a, Act::Toggle { id, on: false } if id == "chroma_on")), "the picker has the chroma switch");
        assert!(!menu.acts.iter().any(|a| matches!(a, Act::Slider { id, .. } if id == "chroma_speed")), "and its speed only while it is on");
        state.event(&mut settings, "chroma_on", 1.0);
        for _ in 0..3 {
            menu.page_frame(&settings, &state, 2, input(None));
        }
        assert!(menu.acts.iter().any(|a| matches!(a, Act::Toggle { id, on: true } if id == "chroma_on")));
        assert!(menu.acts.iter().any(|a| matches!(a, Act::Slider { id, .. } if id == "chroma_speed")));
        // Another colour has no chroma.
        let mut other = PanelState::default();
        other.event(&mut settings, "tab_2", 1.0);
        other.event(&mut settings, "choose_bg_color", 1.0);
        other.event(&mut settings, &format!("pick_{}", crate::config::CUSTOM_ROW), 1.0);
        let mut menu = GuiMenu::default();
        for _ in 0..120 {
            menu.page_frame(&settings, &other, 2, input(None));
        }
        assert!(!menu.acts.iter().any(|a| matches!(a, Act::Toggle { id, .. } if id == "chroma_on")));
    }

    #[test]
    fn a_preset_picked_in_the_picker_is_kept_by_apply() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        state.event(&mut settings, "choose_hit_color", 1.0);
        state.event(&mut settings, &format!("pick_{}", crate::config::CUSTOM_ROW), 1.0);
        state.event(&mut settings, "cp_p0", 1.0);
        state.event(&mut settings, "cp_star", 1.0);
        state.event(&mut settings, "ed_ok", 1.0);
        assert!(state.picker_view().is_none());
        assert_eq!(crate::config::color_rgb(settings.hit_color), 0xC62828);
    }

    fn profiles_page() -> (Settings, PanelState, GuiMenu) {
        let mut settings = Settings::default();
        settings.menu_prefs.active_profile = Some("Ranked".to_owned());
        let state = PanelState::with_profiles(vec![
            crate::profile_store::Entry { name: "Ranked".into(), icon: 0, starred: false, key: String::new() },
            crate::profile_store::Entry { name: "Scrims".into(), icon: 2, starred: true, key: "KeyS".into() },
        ]);
        let mut menu = GuiMenu::default();
        menu.virt = Some(menu_v2::PROFILES);
        for _ in 0..120 {
            menu.page_frame(&settings, &state, 6, input(None));
        }
        (settings, state, menu)
    }

    fn press_of(menu: &mut GuiMenu, scene: &Scene, wanted: &str) -> Option<Vec2> {
        let n = menu.acts.iter().position(|a| matches!(a, Act::Press(id) if id == wanted))?;
        let r = scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(Hit::Act(n)))?.rect;
        Some(Vec2::new(r.x + r.w / 2.0, r.y + r.h / 2.0))
    }

    #[test]
    fn a_click_that_is_over_in_one_frame_still_starts_a_field_and_a_slider() {
        let (settings, state, mut menu) = profiles_page();
        let (scene, _) = menu.page_frame(&settings, &state, 6, input(None));
        let at = {
            let n = menu.acts.iter().position(|a| matches!(a, Act::Field { id, .. } if id == "prof_new")).unwrap();
            let r = scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(Hit::Act(n))).unwrap().rect;
            Some(Vec2::new(r.x + r.w / 2.0, r.y + r.h / 2.0))
        };
        // The button goes down and up inside one frame, as at a high frame rate.
        menu.page_frame(&settings, &state, 6, Input { pressed: true, held: false, ..input(at) });
        assert!(menu.wants_text(), "the field has the keyboard");
    }

    #[test]
    fn the_profiles_page_has_a_card_to_create_and_one_for_each_profile_and_a_tab_for_favorites() {
        let (settings, state, mut menu) = profiles_page();
        let (scene, _) = menu.page_frame(&settings, &state, 6, input(None));
        for id in ["prof_create", "prof_apply_0", "prof_apply_1", "prof_star_0", "prof_key_0", "prof_key_1", "prof_controls", "prof_tab_1", "prof_to_codes"] {
            assert!(menu.acts.iter().any(|a| matches!(a, Act::Press(p) if p == id)), "{id}");
        }
        assert!(menu.acts.iter().any(|a| matches!(a, Act::Field { id, .. } if id == "prof_new")));
        assert_eq!(menu.acts.iter().filter(|a| matches!(a, Act::CardMenu(_))).count(), 2);
        // The Favorites tab shows only the starred profile and no card to create.
        let at = press_of(&mut menu, &scene, "prof_tab_1").unwrap();
        menu.page_frame(&settings, &state, 6, Input { pressed: true, held: true, ..input(Some(at)) });
        menu.page_frame(&settings, &state, 6, input(Some(at)));
        menu.page_frame(&settings, &state, 6, input(None));
        assert!(menu.acts.iter().any(|a| matches!(a, Act::Press(p) if p == "prof_apply_1")));
        assert!(!menu.acts.iter().any(|a| matches!(a, Act::Press(p) if p == "prof_apply_0" || p == "prof_create")));
    }

    #[test]
    fn a_card_applies_on_a_click_and_its_menu_can_rename_it() {
        let (settings, state, mut menu) = profiles_page();
        let (scene, _) = menu.page_frame(&settings, &state, 6, input(None));
        // The dots open the menu, whose items are events for the profile.
        let n = menu.acts.iter().position(|a| matches!(a, Act::CardMenu(m) if m.slot == 1)).unwrap();
        let r = scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(Hit::Act(n))).unwrap().rect;
        let dots = Some(Vec2::new(r.x + r.w / 2.0, r.y + r.h / 2.0));
        menu.page_frame(&settings, &state, 6, Input { pressed: true, held: true, ..input(dots) });
        menu.page_frame(&settings, &state, 6, input(dots));
        let (scene, _) = menu.page_frame(&settings, &state, 6, input(dots));
        for id in ["prof_apply_1", "prof_clone_1", "prof_delete_1", "prof_share_1", "prof_icon_1", "prof_star_1", "prof_rename_go_1"] {
            assert!(menu.acts.iter().any(|a| matches!(a, Act::Press(p) if p == id)), "{id} is in the menu");
        }
        // Rename starts a field on the card with the name in it.
        let at = press_of(&mut menu, &scene, "prof_rename_go_1").unwrap();
        menu.page_frame(&settings, &state, 6, Input { pressed: true, held: true, ..input(Some(at)) });
        menu.page_frame(&settings, &state, 6, input(Some(at)));
        assert_eq!(menu.renaming, Some(1));
        assert_eq!(menu.field.as_ref().map(|(id, text)| (id.as_str(), text.as_str())), Some(("prof_rename_1", "Scrims")));
        menu.page_frame(&settings, &state, 6, input(None));
        assert!(menu.acts.iter().any(|a| matches!(a, Act::Field { id, .. } if id == "prof_rename_1")));
        // A press on a card applies it.
        let (settings, state, mut menu) = profiles_page();
        let (scene, _) = menu.page_frame(&settings, &state, 6, input(None));
        let at = press_of(&mut menu, &scene, "prof_apply_0").unwrap();
        menu.page_frame(&settings, &state, 6, Input { pressed: true, held: true, ..input(Some(at)) });
        let (_, actions) = menu.page_frame(&settings, &state, 6, input(Some(at)));
        assert!(actions.iter().any(|a| matches!(a, Action::Event(id) if id == "prof_apply_0")), "{actions:?}");
    }

    #[test]
    fn a_search_match_opens_its_page_and_the_row_glows_then_fades() {
        let (settings, state, mut menu) = profiles_page();
        let actions = menu.local_press("jump_4:zoom_smooth", None).expect("a jump is a page change");
        assert_eq!(actions, vec![Action::Event("tab_4".to_owned())]);
        assert_eq!(menu.virt, None);
        assert_eq!(menu.jump.as_ref().map(|(id, _)| id.as_str()), Some("zoom_smooth"));
        // The row is scrolled to once the page is built, and the glow runs out after a few seconds.
        let mut state = state;
        state.event(&mut Settings::default(), "tab_4", 1.0);
        for _ in 0..3 {
            menu.page_frame(&settings, &state, 4, input(None));
        }
        assert!(menu.jump_scrolled);
        for _ in 0..400 {
            menu.page_frame(&settings, &state, 4, input(None));
        }
        assert!(menu.jump.is_none(), "the glow is over");
    }

    #[test]
    fn the_page_of_a_mod_or_an_effect_says_by_vantage_and_a_general_page_does_not() {
        let says = |scene: &Scene| scene.primitives.iter().any(|primitive| matches!(primitive, Primitive::Text { text, .. } if text == "by Vantage"));
        let settings = Settings::default();
        let mut state = PanelState::default();
        // The Zoom page.
        state.event(&mut Settings::default(), "tab_4", 1.0);
        let mut menu = GuiMenu::default();
        let (scene, _) = menu.page_frame(&settings, &state, 4, input(None));
        assert!(says(&scene), "a mod's own page");
        // An effect's page.
        let mut menu = GuiMenu::default();
        menu.show_virtual(menu_v2::EFFECT_PAGE + 4);
        let (scene, _) = menu.page_frame(&settings, &state, 6, input(None));
        assert!(says(&scene), "an effect's page");
        // The Keybinds page is the menu's own.
        let mut menu = GuiMenu::default();
        menu.show_virtual(101);
        let (scene, _) = menu.page_frame(&settings, &state, 6, input(None));
        assert!(!says(&scene));
    }

    #[test]
    fn every_sidebar_entry_fits_above_the_player() {
        let settings = Settings::default();
        let state = PanelState::default();
        let mut menu = GuiMenu::default();
        for _ in 0..120 {
            menu.page_frame(&settings, &state, 6, input(None));
        }
        let (scene, _) = menu.page_frame(&settings, &state, 6, input(None));
        let top_of = |hit: Hit| scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(hit)).map(|r| r.rect);
        let bell = top_of(Hit::Bell).expect("the player's bell");
        let mut last = 0.0f32;
        for target in [0, 8, menu_v2::PROFILES, menu_v2::THEMES] {
            let r = top_of(Hit::Nav(target)).unwrap_or_else(|| panic!("entry {target}"));
            last = last.max(r.bottom());
        }
        assert!(last <= bell.bottom() - bell.h, "the last entry ends at {last}, above the player at {}", bell.y);
    }

    #[test]
    fn a_slider_follows_the_pointer_while_the_button_is_held() {
        let mut settings = Settings::default();
        let mut state = PanelState::default();
        state.event(&mut settings, "tab_16", 1.0);
        let mut menu = GuiMenu::default();
        for _ in 0..120 {
            menu.page_frame(&settings, &state, 16, input(None));
        }
        let (scene, _) = menu.page_frame(&settings, &state, 16, input(None));
        let n = menu.acts.iter().position(|a| matches!(a, Act::Slider { .. })).expect("a slider");
        let track = scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(Hit::Act(n))).unwrap().rect;
        let y = track.y + track.h / 2.0;
        let mut sent = Vec::new();
        let mut at = |x: f32, pressed: bool| {
            let (_, actions) = menu.page_frame(&settings, &state, 16, Input { pressed, held: true, ..input(Some(Vec2::new(x, y))) });
            sent.extend(actions);
        };
        at(track.x + track.w * 0.2, true);
        at(track.x + track.w * 0.4, false);
        at(track.x + track.w * 0.6, false);
        at(track.x + track.w * 0.8, false);
        let values: Vec<f32> = sent.iter().filter_map(|a| match a { Action::EventValue(_, v) => Some(*v), _ => None }).collect();
        assert!(values.len() >= 3, "a drag sends a value for each place the pointer reaches: {values:?}");
        assert!(values.windows(2).all(|w| w[1] >= w[0]), "and they rise as the pointer moves right: {values:?}");
    }

    #[test]
    fn a_profile_can_be_renamed_by_typing_in_its_card() {
        let (settings, state, mut menu) = profiles_page();
        let (scene, _) = menu.page_frame(&settings, &state, 6, input(None));
        let n = menu.acts.iter().position(|a| matches!(a, Act::CardMenu(m) if m.slot == 1)).unwrap();
        let r = scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(Hit::Act(n))).unwrap().rect;
        let dots = Some(Vec2::new(r.x + r.w / 2.0, r.y + r.h / 2.0));
        menu.page_frame(&settings, &state, 6, Input { pressed: true, held: true, ..input(dots) });
        menu.page_frame(&settings, &state, 6, input(dots));
        let (scene, _) = menu.page_frame(&settings, &state, 6, input(dots));
        let at = press_of(&mut menu, &scene, "prof_rename_go_1").unwrap();
        menu.page_frame(&settings, &state, 6, Input { pressed: true, held: true, ..input(Some(at)) });
        menu.page_frame(&settings, &state, 6, input(Some(at)));
        // Typing goes to the card's field and Enter hands the name to the settings.
        let keys = |names: &[&str]| typed_from_keys(&names.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(), false);
        let mut sent = Vec::new();
        for names in [&["Backspace"][..], &["KeyX"][..], &["Enter"][..]] {
            let (_, actions) = menu.page_frame(&settings, &state, 6, Input { typed: keys(names), ..input(None) });
            sent.extend(actions);
        }
        let texts: Vec<_> = sent.iter().filter_map(|a| match a { Action::Text { id, text, submit } => Some((id.as_str(), text.as_str(), *submit)), _ => None }).collect();
        assert!(texts.iter().any(|(id, text, submit)| *id == "prof_rename_1" && *text == "Scrimx" && *submit), "{texts:?}");
    }

    #[test]
    fn a_slider_picks_its_value_along_the_track_and_snaps_to_the_step() {
        let track = Rect::new(100.0, 0.0, 200.0, 4.0);
        assert_eq!(slider_value(100.0, track, 0.0, 10.0, 1.0), 0.0);
        assert_eq!(slider_value(300.0, track, 0.0, 10.0, 1.0), 10.0);
        assert_eq!(slider_value(203.0, track, 0.0, 10.0, 1.0), 5.0);
        assert_eq!(slider_value(-50.0, track, 0.0, 10.0, 1.0), 0.0);
    }

    #[test]
    fn keys_type_characters_and_shift_changes_them() {
        let keys = |names: &[&str], shift| typed_from_keys(&names.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(), shift);
        let t = keys(&["KeyA", "Digit1", "Space", "Minus"], false);
        assert_eq!(&t.chars[..usize::from(t.len)], &['a', '1', ' ', '-']);
        let t = keys(&["KeyA", "Digit1", "Minus"], true);
        assert_eq!(&t.chars[..usize::from(t.len)], &['A', '!', '_']);
        let t = keys(&["Backspace", "Enter", "ShiftLeft"], false);
        assert!(t.backspaces == 1 && t.submit && t.len == 0);
    }

    #[test]
    fn numbers_show_as_many_decimals_as_the_step() {
        assert_eq!(number(5.0, 1.0), "5");
        assert_eq!(number(0.25, 0.01), "0.25");
        assert_eq!(number(1.5, 0.1), "1.5");
    }

    #[test]
    fn dragging_a_card_over_another_cell_and_letting_go_sends_its_new_place_and_is_not_a_click() {
        let settings = Settings::default();
        let state = PanelState::default();
        let mut menu = GuiMenu::default();
        // Two frames lay the grid out and let the hover settle on the first card.
        let (scene, _) = menu.frame(&settings, &state, input(None));
        let card = |n: usize| scene.regions.iter().find(|r| Hit::from_id(r.id) == Some(Hit::Card(n))).unwrap().rect;
        let (from, to) = (card(0), card(2));
        let start = Vec2::new(from.x + from.w / 2.0, from.y + from.h / 3.0);
        menu.frame(&settings, &state, input(Some(start)));
        menu.frame(&settings, &state, Input { pressed: true, held: true, ..input(Some(start)) });
        let over = Vec2::new(to.x + to.w / 2.0, to.y + to.h / 3.0);
        menu.frame(&settings, &state, Input { held: true, ..input(Some(over)) });
        let (_, actions) = menu.frame(&settings, &state, input(Some(over)));
        assert_eq!(actions, vec![Action::EventValue(format!("move_{}", crate::menu_controls::MODS[0].0), 2.0)], "{actions:?}");
    }

    #[test]
    fn the_text_keys_fit_the_hosts_reserved_key_limit_with_room_for_the_menu_key() {
        let keys = text_keys();
        assert!(keys.len() < 64, "{} keys", keys.len());
        let mut unique = keys.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), keys.len());
        for needed in ["Backspace", "Enter", "Escape", "ShiftLeft", "KeyA", "Digit0", "Space"] {
            assert!(keys.iter().any(|k| k == needed), "{needed} missing");
        }
    }
}
