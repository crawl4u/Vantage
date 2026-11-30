//! The Tab List's piece of the HUD document and its binding values.
//!
//! The document holds one panel of row slots, each bound to its text (and the local player's to its ping), so a name or
//! its details changing only changes bindings. It is written again when the layout changes: the number of rows, how wide
//! a column is, or the settings. While the list is shut nothing is in the document at all.

use super::{label, num, push_u, q, signed, text_width, write_rgba};
use crate::config::Settings;
use crate::effects::{EffectSettings, TAB_PING_STYLES, colour_rgb};
use crate::tab_list::{self, Row, View};

/// Margin round the rows inside the list's box, in GUI pixels (Java's list leaves one).
const PAD: f32 = 1.0;
/// The height of a line of text; a row at least this tall holds it whole.
const TEXT: f32 = 9.0;
/// Space between the screen's top edge and the list when it is fully out (Java starts its list ten pixels down).
const TOP: f32 = 10.0;
/// Narrowest and widest a column gets, and the steps its width moves in so a joining player rarely changes it.
const MIN_COLUMN: f32 = 40.0;
const MAX_COLUMN: f32 = 220.0;
const COLUMN_STEP: f32 = 2.0;
/// Room inside a strip at each end of its text.
const INSET: f32 = 2.0;
/// Room between a name and the details or ping after it.
const SPACE: f32 = 6.0;
/// A head's side and the room it takes before the name: eight pixels of face and one of gap.
const HEAD: f32 = 8.0;
const HEAD_SPACE: f32 = 9.0;

/// The list's measurements for the rows it has now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Geometry {
    pub columns: usize,
    pub per_column: usize,
    pub slots: usize,
    pub column_width: f32,
    pub column_gap: f32,
    pub row_gap: f32,
    pub row_height: f32,
    pub width: f32,
    pub height: f32,
}

/// The widest line of `rows`: the name, its details and the ping, as each draws.
fn line_widths(rows: &[Row], settings: &EffectSettings) -> f32 {
    rows.iter()
        .map(|row| {
            let mut width = text_width(&visible(&row.name)) + if settings.tab_head { HEAD_SPACE } else { 0.0 };
            if !row.detail.is_empty() {
                width += SPACE + text_width(&visible(&row.detail));
            }
            if settings.tab_ping {
                if let Some(ms) = row.ping {
                    width += SPACE + text_width(&ping_text(ms, settings.tab_ping_style));
                }
            }
            width
        })
        .fold(0.0, f32::max)
}

/// `text` without the game's colour codes (a section sign and the character after it), which take no room.
fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{a7}' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// The text of a ping: its number, and its unit when the style asks for it.
pub(super) fn ping_text(ms: u32, style: usize) -> String {
    if style.min(TAB_PING_STYLES.len() - 1) == 1 { format!("{ms}ms") } else { ms.to_string() }
}

/// The list's measurements, or none while it has no rows.
pub(super) fn geometry(view: &View, settings: &EffectSettings) -> Option<Geometry> {
    if view.rows.is_empty() {
        return None;
    }
    let (columns, per_column) = tab_list::layout(view.rows.len());
    let (column_gap, row_gap) = (settings.tab_col_gap.clamp(0.0, 16.0).round(), settings.tab_row_gap.clamp(0.0, 4.0).round());
    let row_height = settings.tab_row_height.clamp(8.0, 16.0).round();
    let wanted = line_widths(&view.rows, settings) + INSET * 2.0;
    let column_width = ((wanted / COLUMN_STEP).ceil() * COLUMN_STEP).clamp(MIN_COLUMN, MAX_COLUMN);
    Some(Geometry {
        columns,
        per_column,
        slots: view.rows.len(),
        column_width,
        column_gap,
        row_gap,
        row_height,
        width: columns as f32 * column_width + (columns as f32 - 1.0) * column_gap + PAD * 2.0,
        height: per_column as f32 * row_height + (per_column as f32 - 1.0) * row_gap + PAD * 2.0,
    })
}

/// What the document depends on: the layout and every setting that changes how it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Key {
    geometry: Geometry,
    widget: [u32; 4],
    body: [u32; 4],
    name: [u32; 3],
    row_round: u32,
    body_round: u32,
    shadow: bool,
    /// The row of the server's list each slot's head belongs to, when heads are on.
    heads: Option<Vec<usize>>,
    /// The row that shows a ping: the local player's, the only one the game reports.
    ping_slot: Option<usize>,
}

/// The row that shows a ping, when pings are on.
fn ping_slot(view: &View, settings: &EffectSettings) -> Option<usize> {
    if settings.tab_ping { view.rows.iter().position(|row| row.ping.is_some()) } else { None }
}

/// The document's key for `view`, or none while nothing is shown.
pub(super) fn key(view: &View, settings: &Settings) -> Option<Key> {
    if !view.shown() {
        return None;
    }
    let fx = &settings.effects;
    let bits = |colour: usize, opacity: f32| {
        let [r, g, b] = colour_rgb(colour);
        [r.to_bits(), g.to_bits(), b.to_bits(), (opacity / 100.0).to_bits()]
    };
    Some(Key {
        geometry: geometry(view, fx)?,
        widget: bits(fx.tab_widget_colour, fx.tab_widget_opacity),
        body: bits(fx.tab_body_colour, if fx.tab_body_on { fx.tab_body_opacity } else { 0.0 }),
        name: colour_rgb(fx.tab_name_colour).map(f32::to_bits),
        row_round: if fx.tab_rounded { fx.tab_row_round.clamp(0.0, 4.0) } else { 0.0 }.to_bits(),
        body_round: if fx.tab_rounded { fx.tab_body_round.clamp(0.0, 8.0) } else { 0.0 }.to_bits(),
        shadow: fx.tab_shadow,
        heads: fx.tab_head.then(|| view.rows.iter().map(|row| row.head.unwrap_or(usize::MAX)).collect()),
        ping_slot: ping_slot(view, fx),
    })
}

fn colour_of(bits: [u32; 4]) -> [f32; 4] {
    bits.map(f32::from_bits)
}

/// `#tab_<kind><n>`: a row slot's binding (`t` text, `p` ping text, `q` ping colour).
fn slot_binding(kind: char, n: usize) -> String {
    let mut name = String::from("#tab_");
    name.push(kind);
    push_u(&mut name, n as u64);
    name
}

/// The reserved host binding that carries the head of row `row` of the server's player list. The host defines the
/// name (`ui::mod_panel::local_player_head::roster_head`); a test in the client keeps the two the same.
#[must_use]
pub fn roster_head_binding(row: usize) -> String {
    format!("#roster_head_{row}")
}

/// The binding that moves the whole list for the slide.
const OFFSET: &str = "#tab_off";

/// A rounded rectangle filling its panel, in `color`.
fn background(o: &mut String, name: &str, color: [f32; 4], radius: f32) {
    o.push_str(r##"{\""##);
    o.push_str(name);
    o.push_str(r##"\":{\"type\":\"custom\",\"renderer\":\"cinnabar_rounded_rectangle\",\"radius\":"##);
    num(o, f64::from(radius));
    o.push_str(r##",\"color\":"##);
    write_rgba(o, color);
    o.push_str(r##",\"size\":[\"100%\",\"100%\"]}}"##);
}

/// The list's panel, written as the root's child. Nothing is written for a key of none.
pub(super) fn part(o: &mut String, key: &Key) {
    let g = key.geometry;
    // The root fills the screen and holds the list at the top middle; a binding moves the list for the slide.
    o.push_str(r##"{\"etab\":{\"type\":\"panel\",\"size\":[\"100%\",\"100%\"],\"controls\":[{\"tabwrap\":{\"type\":\"panel\",\"size\":["##);
    num(o, f64::from(g.width));
    o.push(',');
    num(o, f64::from(g.height));
    o.push_str(r##"],\"anchor_from\":\"top_middle\",\"anchor_to\":\"top_middle\",\"offset\":[0,"##);
    signed(o, TOP);
    o.push_str(r##"],\"bindings\":[{\"binding_name\":\""##);
    o.push_str(OFFSET);
    o.push_str(r##"\",\"binding_name_override\":\"#offset\"}],\"controls\":["##);
    background(o, "body", colour_of(key.body), f32::from_bits(key.body_round));
    for n in 0..g.slots {
        let (column, row) = (n / g.per_column, n % g.per_column);
        let at = [PAD + column as f32 * (g.column_width + g.column_gap), PAD + row as f32 * (g.row_height + g.row_gap)];
        o.push_str(r##",{\"r"##);
        push_u(o, n as u64);
        o.push_str(r##"\":{\"type\":\"panel\",\"size\":["##);
        num(o, f64::from(g.column_width));
        o.push(',');
        num(o, f64::from(g.row_height));
        o.push_str(r##"],\"anchor_from\":\"top_left\",\"anchor_to\":\"top_left\",\"offset\":["##);
        num(o, f64::from(at[0]));
        o.push(',');
        num(o, f64::from(at[1]));
        o.push_str(r##"],\"controls\":["##);
        background(o, "w", colour_of(key.widget), f32::from_bits(key.row_round));
        // The name and what follows it share one text so they read as a line; the ping is right-aligned.
        let head = key.heads.is_some();
        let size = [g.column_width - INSET * 2.0 - if head { HEAD_SPACE } else { 0.0 }, TEXT];
        if let Some(heads) = key.heads.as_ref().and_then(|heads| heads.get(n)).filter(|row| **row != usize::MAX) {
            let top = ((g.row_height - HEAD) / 2.0).max(0.0);
            o.push_str(r##",{\"h\":{\"type\":\"image\",\"size\":["##);
            num(o, f64::from(HEAD));
            o.push(',');
            num(o, f64::from(HEAD));
            o.push_str(r##"],\"anchor_from\":\"top_left\",\"anchor_to\":\"top_left\",\"offset\":["##);
            num(o, f64::from(INSET / 2.0));
            o.push(',');
            num(o, f64::from(top));
            o.push_str(r##"],\"bindings\":[{\"binding_name\":\""##);
            o.push_str(&roster_head_binding(*heads));
            o.push_str(r##"\",\"binding_name_override\":\"#texture\"}]}}"##);
        }
        let text_left = INSET + if head { HEAD_SPACE } else { 0.0 };
        let name = [f32::from_bits(key.name[0]), f32::from_bits(key.name[1]), f32::from_bits(key.name[2]), 1.0];
        let text_top = ((g.row_height - TEXT) / 2.0).max(0.0);
        label(o, "n", &slot_binding('t', n), true, name, None, 1.0, size, [text_left, text_top], "left", key.shadow);
 if key.ping_slot == Some(n) {
            label(o, "p", &slot_binding('p', n), true, [1.0; 4], Some(&slot_binding('q', n)), 1.0, size, [INSET, text_top], "right", key.shadow);
        }
        o.push_str("]}}");
    }
    o.push_str("]}}]}}");
}

/// The text a row shows after the slot's name: the name, then its details.
fn line_text(row: &Row) -> String {
    if row.detail.is_empty() {
        row.name.clone()
    } else {
        format!("{}  {}", row.name, row.detail)
    }
}

/// Where the list's top edge sits while it slides: [`TOP`] below the screen's top when out, all of the way above it when shut.
fn slide_offset(open: u8, height: f32) -> f32 {
    TOP - (height + TOP) * (1.0 - f32::from(open) / 100.0)
}

/// The list's binding values: written whole with the layer, and only what changed with a patch.
pub(super) fn values(o: &mut String, member: &mut impl FnMut(&mut String, &str), view: &View, previous: Option<&View>, settings: &Settings) {
    let fx = &settings.effects;
    let Some(g) = geometry(view, fx).filter(|_| view.shown()) else {
        return;
    };
    let before = previous.filter(|before| before.shown());
    if before.is_none_or(|before| before.open != view.open || before.rows.len() != view.rows.len()) {
        member(o, OFFSET);
        o.push_str("[0,");
        signed(o, slide_offset(view.open, g.height));
        o.push(']');
    }
    for n in 0..g.slots {
        let row = &view.rows[n];
        let was = before.and_then(|before| before.rows.get(n));
        if was.is_none_or(|was| line_text(was) != line_text(row)) {
            member(o, &slot_binding('t', n));
            q(o, &line_text(row));
        }
        if ping_slot(view, fx) == Some(n) && was.is_none_or(|was| was.ping != row.ping) {
            member(o, &slot_binding('p', n));
            q(o, &row.ping.map(|ms| ping_text(ms, fx.tab_ping_style)).unwrap_or_default());
            member(o, &slot_binding('q', n));
            write_rgba(o, row.ping.map_or([1.0; 4], tab_list::ping_colour));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(count: usize) -> Vec<Row> {
        (0..count).map(|n| Row { name: format!("Player{n}"), ..Row::default() }).collect()
    }

    fn open(rows: Vec<Row>) -> View {
        View { rows, open: 100 }
    }

    #[test]
    fn the_list_measures_its_columns_and_stays_in_one_piece() {
        let settings = EffectSettings::default();
        assert!(geometry(&View::default(), &settings).is_none());
        let one = geometry(&open(rows(3)), &settings).unwrap();
        assert_eq!((one.columns, one.per_column, one.slots), (1, 3, 3));
        let big = geometry(&open(rows(45)), &settings).unwrap();
        assert_eq!((big.columns, big.per_column), (3, 15));
        assert!(big.width > one.width && big.height > one.height);
        assert_eq!(one.column_width % COLUMN_STEP, 0.0, "widths move in steps");
    }

    #[test]
    fn the_document_and_values_are_valid_json_for_every_size() {
        let mut settings = Settings::default();
        settings.effects.tab_on = true;
        for count in [1, 7, 21, 80] {
            let view = open(rows(count));
            let key = key(&view, &settings).unwrap();
            let mut document = String::new();
            part(&mut document, &key);
            // The document is written escaped, to sit in a JSON string: unescape it and it must parse.
            let json: serde_json::Value = serde_json::from_str(&format!("\"{document}\"")).and_then(|text: String| serde_json::from_str(&text)).unwrap_or_else(|error| panic!("{count} players: {error}"));
            assert!(json.get("etab").is_some());
            let mut patch = String::from("{");
            let mut first = true;
            values(&mut patch, &mut |o, name| {
                if !first {
                    o.push(',');
                }
                first = false;
                o.push('"');
                o.push_str(name);
                o.push_str("\":");
            }, &view, None, &settings);
            patch.push('}');
            let values: serde_json::Value = serde_json::from_str(&patch).unwrap_or_else(|error| panic!("{count} players: {error}: {patch}"));
            assert_eq!(values.as_object().unwrap().keys().filter(|name| name.starts_with("#tab_t")).count(), count);
        }
    }

    #[test]
    fn a_patch_carries_only_what_changed() {
        let mut settings = Settings::default();
        settings.effects.tab_on = true;
        let before = open(vec![Row { name: "Alex".into(), ping: Some(40), ..Row::default() }, Row { name: "Sam".into(), ..Row::default() }]);
        let mut after = before.clone();
        after.rows[1].name = "Sammy".into();
        let mut patch = String::new();
        let mut first = true;
        values(&mut patch, &mut |o, name| {
            if !first {
                o.push(',');
            }
            first = false;
            o.push('"');
            o.push_str(name);
            o.push_str("\":");
        }, &after, Some(&before), &settings);
        assert!(patch.contains("#tab_t1") && !patch.contains("#tab_t0") && !patch.contains("#tab_p0"), "{patch}");
        assert!(!patch.contains(OFFSET), "the slide did not move");
    }

    #[test]
    fn a_shut_list_writes_nothing_and_a_sliding_one_moves() {
        let mut settings = Settings::default();
        settings.effects.tab_on = true;
        assert!(key(&View { rows: rows(2), open: 0 }, &settings).is_none());
        assert!(key(&open(Vec::new()), &settings).is_none());
        let shut = slide_offset(0, 100.0);
        let out = slide_offset(100, 100.0);
        assert!(shut <= -100.0 && out == TOP, "{shut} {out}");
    }
}


#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn the_biggest_list_stays_well_inside_the_surface_limits() {
        let mut settings = Settings::default();
        settings.effects.tab_on = true;
        let rows: Vec<Row> = (0..80).map(|n| Row { name: format!("Player{n}"), ping: (n == 0).then_some(40), ..Row::default() }).collect();
        let view = View { rows, open: 100 };
        let key = key(&view, &settings).unwrap();
        let mut document = String::new();
        part(&mut document, &key);
        assert!(document.len() < 64 * 1024, "{} bytes of a 192 KiB surface that the other elements share", document.len());
        let mut patch = String::new();
        let mut count = 0;
        values(&mut patch, &mut |_, _| count += 1, &view, None, &settings);
        assert!(count < 100, "{count} bindings of a surface that holds 512");
    }
}
