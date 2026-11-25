//! The settings menu's panel JSON, in the shared Waypoints look (see `tools/menukit.py`).
//!
//! The document is generated once and embedded in the component as its panel bundle (see the
//! pack tool), so the mod never sends it at run time: copying it would cost a callback's worth
//! of fuel. The mod sends `patch`es with its controls' values and which tab is open; `build`
//! is the whole panel, for the bundle and for a changed menu key. The host draws every value,
//! flips switches, drags sliders and opens dropdowns.

use crate::config::Element;
use crate::menu_controls::{
    ALTERNATES, COLLECTION, CONTROLS, DD_PAD, DD_ROW, DD_ROWS, CHUNKS, CHUNK_ENDS, DOC_CHUNKS, DOC_CONTROLS, DOC_LENS, GROWTH, HEIGHT, Kind, MODS, MODS_PAGE, MOVE, SCREEN, SHIFTS, TABS, TAILS, VARIANTS, WIDTH,
};
use crate::crosshair::{self, Ring, Target};
use crate::crosshair_config::CrosshairSettings;
use crate::menu_tabset::TAB_CONTROLS;

/// A control's current value, as the mod sees it.
pub enum Value<'a> {
    Toggle(bool),
    /// Value, minimum, maximum, step.
    Slider(f64, f64, f64, f64),
    /// Selected index and the options.
    Choice(usize, &'a [&'a str]),
    /// The bound key.
    Key(&'a str),
    /// A button's text; `None` keeps the generated label.
    Button(Option<&'a str>),
    /// A native text field's text.
    Text(&'a str),
}


/// A key no keyboard sends, as the panel's own toggle key: Cinnabar needs one, but these menus
/// open from Mods Core, or with a key the player sets.
pub const NO_KEY: &str = "F24";


/// Whether the player set a menu key of their own (F10 belongs to Mods Core).
pub fn has_own_key(key: &str) -> bool {
    !key.is_empty() && key != "None" && key != "F10" && key != NO_KEY
}

/// Which tab an event id opens, if it is a tab.
pub fn tab_event(id: &str) -> Option<usize> {
    id.strip_prefix("tab_").and_then(|n| n.parse().ok()).filter(|n| *n < TABS.len())
}

/// Appends document `n`, already escaped to sit inside a JSON string: the pieces it is made of
/// (`DOC_CHUNKS`), copied from the one text that holds every distinct piece.
pub fn push_document(o: &mut String, n: usize) {
    for &piece in DOC_CHUNKS[n] {
        let end = CHUNK_ENDS[usize::from(piece)] as usize;
        let start = if piece == 0 { 0 } else { CHUNK_ENDS[usize::from(piece) - 1] as usize };
        o.push_str(&CHUNKS[start..end]);
    }
}

/// Document `n` as one string (tests).
#[cfg(test)]
pub fn document_text(n: usize) -> String {
    let mut o = String::with_capacity(DOC_LENS[n]);
    push_document(&mut o, n);
    o
}

/// Which document the host is sent for a page: usually the page's own, but Armor status (which has
/// no box) gets a second document for pages that have one (the Style page), and so do the elements
/// that have cards of their own there (`VARIANTS`: a document holds only the cards of the element
/// edited, instead of every element's, so a page stays within what the host accepts).
pub fn document_index(tab: usize, selected: usize) -> usize {
    if selected == Element::Armor.index() {
        if let Some((_, document)) = ALTERNATES.iter().find(|(page, _)| *page == tab) {
            return *document;
        }
    }
    if let Some((_, _, document)) = VARIANTS.iter().find(|(page, element, _)| *page == tab && *element == selected) {
        return *document;
    }
    tab.min(TABS.len() - 1)
}

/// The colour picker popup's size and the boxes in it, in popup units (`PICKER_*` and `popups` in menukit.py): its saturation /
/// brightness square (left, top, width, height) and its hue strip.
pub const PICKER_W: f32 = 138.0;
pub const PICKER_H: f32 = 206.0;
pub const PICKER_SV: [f32; 4] = [34.0, 16.0, 84.0, 82.0];
pub const PICKER_HUE: [f32; 4] = [34.0, 102.0, 84.0, 8.0];
/// The vertical opacity strip (opaque at the top), and its checkerboard / colour slices.
pub const PICKER_OP: [f32; 4] = [122.0, 16.0, 8.0, 82.0];
pub const PICKER_OP_SLICES: usize = 10;
/// The preset grid: its top left, a cell's side and the gap, in two columns (dark, light) of `PRESETS.len() / 2` rows.
pub const PICKER_PRESET: [f32; 4] = [8.0, 16.0, 10.0, 2.0];
/// The preset colours, a dark and a light one for each hue, row by row (`PRESETS` in menukit.py draws the same ones).
pub const PRESETS: [u32; 14] = [
    0xC6_2828, 0xFF_6B6B, 0xE6_5100, 0xFF_A94D, 0xF2_B600, 0xFF_E066, 0x2E_9E3E, 0x69_DB7C, 0x0E_9AA7, 0x66_D9E8, 0x1C_5FD4, 0x74_A7FF, 0xB5_179E, 0xF0_6ACF,
];

/// The colour of hue `h`, saturation `s` and brightness `v` (each 0 to 1) as red, green and blue from 0 to 1.
pub fn hsv_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = if h.is_finite() { h.clamp(0.0, 1.0) } else { 0.0 };
    let (s, v) = (s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
    let sector = (h * 6.0).min(5.999_999);
    let f = sector - sector.floor();
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match sector as u32 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// The hue, saturation and brightness (each 0 to 1) of a colour's red, green and blue.
pub fn rgb_hsv(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    [h, if max <= 0.0 { 0.0 } else { d / max }, max]
}

/// A popup the mod draws: drawn from opening until its fade out has finished, eased open while `open`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pop {
    pub shown: bool,
    pub open: bool,
}

/// The page's scroll bar (see `mod_scroller` in `tools/menukit.py`): how far the page is scrolled,
/// the thumb's place and length along the track, and whether the thumb is held.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bar {
    pub visible: bool,
    pub scroll: f32,
    pub thumb: f32,
    pub thumb_len: f32,
    pub hot: bool,
}

/// The labels of the Mods grid's sort button, in the order of `Flags::sort`.
pub const SORTS: [&str; 3] = ["Sort: Default", "Sort: A to Z", "Sort: On first"];

/// The filter chips of the Mods grid (`FILTERS` in tools/menukit.py): All, On, HUD, Visual, Mechanic, Favorites.
pub const FILTER_CHIPS: usize = 6;

/// The surface's screen name, as a panel bundle names its route.
pub const ROUTE: &str = SCREEN;

fn control(o: &mut String, kind: &str, id: &str, label: &str) {
    o.push_str("{\"kind\":\"");
    o.push_str(kind);
    o.push_str("\",\"id\":");
    q(o, id);
    o.push_str(",\"label\":");
    q(o, label);
}

/// Whether `bytes` needs no escaping in a JSON string: no control character, quote or backslash.
/// Looks at eight bytes at a time (a whole menu is thousands of label bytes, and one byte at a time
/// cost a good part of a page's fuel); the answer is the same as checking every byte.
fn plain(bytes: &[u8]) -> bool {
    const ONES: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = 0x8080_8080_8080_8080;
    // Each test sets a byte's high bit exactly when some byte matches (for the word as a whole):
    // a byte below 0x20, or a byte equal to '"' or '\\' (a zero byte after the XOR).
    let flagged = |w: u64| {
        let below = w.wrapping_sub(ONES * 0x20) & !w;
        let quote = w ^ (ONES * u64::from(b'"'));
        let slash = w ^ (ONES * u64::from(b'\\'));
        (below | (quote.wrapping_sub(ONES) & !quote) | (slash.wrapping_sub(ONES) & !slash)) & HIGH != 0
    };
    let mut chunks = bytes.chunks_exact(8);
    for chunk in &mut chunks {
        let mut word = [0u8; 8];
        word.copy_from_slice(chunk);
        if flagged(u64::from_le_bytes(word)) {
            return false;
        }
    }
    chunks.remainder().iter().all(|&b| b >= 0x20 && b != b'"' && b != b'\\')
}

/// A JSON string.
pub fn q(o: &mut String, s: &str) {
    o.push('"');
    // Nearly every string here is a plain label or option name. One cheap scan and one copy
    // replace the per-character loop, which cost most of a frame's fuel over a whole menu.
    if plain(s.as_bytes()) {
        o.push_str(s);
    } else {
        for ch in s.chars() {
            match ch {
                '"' => o.push_str("\\\""),
                '\\' => o.push_str("\\\\"),
                c if (c as u32) < 0x20 => o.push(' '),
                c => o.push(c),
            }
        }
    }
    o.push('"');
}

pub fn push_u(o: &mut String, mut n: u64) {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    for b in &buf[i..] {
        o.push(*b as char);
    }
}

/// A number with at most three decimals, without float formatting machinery.
pub fn num(o: &mut String, v: f64) {
    let v = if v.is_finite() { v } else { 0.0 };
    let scaled = (v.abs() * 1000.0).round() as u64;
    if v < 0.0 && scaled != 0 {
        o.push('-');
    }
    push_u(o, scaled / 1000);
    let frac = scaled % 1000;
    if frac != 0 {
        o.push('.');
        let digits = [frac / 100, frac / 10 % 10, frac % 10];
        let last = if frac % 100 == 0 { 1 } else if frac % 10 == 0 { 2 } else { 3 };
        for d in &digits[..last] {
            o.push((b'0' + *d as u8) as char);
        }
    }
}

fn rgba(o: &mut String, c: [f32; 4]) {
    o.push('[');
    for (i, v) in c.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        num(o, f64::from(*v));
    }
    o.push(']');
}

/// The corner radii (in box pixels) the preview's rectangles can have: the menu draws each one
/// with a fixed radius, and every rectangle of one kind (the bars, or their outlines) shows in the
/// set that comes nearest to the radius they want. (One flag per set, not per rectangle: a page can
/// bind only so many names.)
/// The most rectangles a look has: four arms (a centre dot is a disc).
pub const PREVIEW_RECTS: usize = 4;
pub const PREVIEW_RADII: [f32; 4] = [0.0, 2.0, 4.0, 7.0];

#[cfg(test)]
mod plain_tests {
    use super::plain;

    fn slow(bytes: &[u8]) -> bool {
        bytes.iter().all(|&b| b >= 0x20 && b != b'"' && b != b'\\')
    }

    #[test]
    fn the_word_check_agrees_with_the_byte_check() {
        // Every byte value at every place of strings that span whole words and a remainder.
        for len in 0..26 {
            for at in 0..len {
                for b in 0..=255u8 {
                    let mut bytes = vec![b'a'; len];
                    bytes[at] = b;
                    assert_eq!(plain(&bytes), slow(&bytes), "len {len} at {at} byte {b}");
                }
            }
        }
        // Mixed text, including UTF-8 (bytes of 0x80 and over).
        let mut seed = 0x1234_5678_u32;
        for _ in 0..20_000 {
            let len = (seed % 40) as usize;
            let bytes: Vec<u8> = (0..len)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    [b'a', b' ', b'"', b'\\', 0x1f, 0x20, 0x7f, 0x80, 0xc3, 0xff, b'0', 0x00][(seed % 12) as usize]
                })
                .collect();
            assert_eq!(plain(&bytes), slow(&bytes), "{bytes:?}");
        }
    }
}

#[cfg(test)]
mod control_limit_tests {
    use crate::menu_controls::{CONTROLS, DOC_CONTROLS};

    #[test]
    fn every_page_fits_the_hosts_control_limit() {
        for (n, controls) in DOC_CONTROLS.iter().enumerate() {
            assert!(controls.len() <= 512, "document {n} has {} controls", controls.len());
            assert!(controls.iter().all(|g| usize::from(*g) < CONTROLS.len()));
            assert!(controls.windows(2).all(|w| w[0] < w[1]), "document {n} lists controls out of order");
        }
    }
}
