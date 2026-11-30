//! The Tab List: which players it shows, how they lay out in columns, how the slide opens and closes it and what a
//! ping looks like. Pure logic with no host calls: `guest.rs` feeds it the player list and the clock, and `hud.rs`
//! draws what it returns.

use crate::roster;

/// Rows in a column before the list starts another, as in Java's list.
pub const ROWS_PER_COLUMN: usize = 20;
/// The most players the list ever shows.
pub const MAX_PLAYERS: usize = 80;

/// One line of the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// The player's name.
    pub name: String,
    /// What follows the name: health and distance, when they are on and the player is near.
    pub detail: String,
    /// The player's ping in milliseconds; only the local player's is known.
    pub ping: Option<u32>,
    /// The row of the server's player list this player is, which names the head to draw.
    pub head: Option<usize>,
}

/// What the list shows this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// The rows, top to bottom, column after column.
    pub rows: Vec<Row>,
    /// How far open the list is in percent: 0 is shut and nothing is drawn, 100 is fully out.
    pub open: u8,
}

impl View {
    /// Whether any of the list is on screen.
    #[must_use]
    pub fn shown(&self) -> bool {
        self.open > 0 && !self.rows.is_empty()
    }
}

/// The columns and the rows in each for `count` players.
#[must_use]
pub fn layout(count: usize) -> (usize, usize) {
    let count = count.min(MAX_PLAYERS);
    if count == 0 {
        return (0, 0);
    }
    let columns = count.div_ceil(ROWS_PER_COLUMN);
    (columns, count.div_ceil(columns))
}

/// The players to list, as indices into `players`: the local player first when asked, then the rest in the
/// server's order, at most `limit` of them (and never more than [`MAX_PLAYERS`]).
#[must_use]
pub fn pick(players: &[roster::Row], self_first: bool, limit: usize) -> Vec<usize> {
    let limit = limit.clamp(1, MAX_PLAYERS);
    let mut order: Vec<usize> = (0..players.len()).collect();
    if self_first {
        // A stable partition: the local player moves up, nobody else changes places.
        order.sort_by_key(|&index| !players[index].local);
    }
    order.truncate(limit);
    order
}

/// The colour of a ping, by the bands OneClient's list uses: green through yellow and orange to red.
#[must_use]
pub fn ping_colour(ms: u32) -> [f32; 4] {
    let hex: u32 = match ms {
        0..=75 => 0x55FF55,
        76..=145 => 0x00AA00,
        146..=200 => 0xFFFF55,
        201..=300 => 0xFFAA00,
        301..=400 => 0xFF5555,
        _ => 0xAA0000,
    };
    [(hex >> 16 & 0xFF) as f32 / 255.0, (hex >> 8 & 0xFF) as f32 / 255.0, (hex & 0xFF) as f32 / 255.0, 1.0]
}

/// The slide's easing: quick at first, settling at the end.
#[must_use]
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Whether the list is open and how far its slide has come.
#[derive(Clone, Debug, Default)]
pub struct Slide {
    /// Toggle mode: whether the last press left the list open.
    toggled: bool,
    /// Whether the key was down on the previous frame, to see a press begin.
    was_held: bool,
    /// How far along the slide is, 0 shut to 1 open.
    progress: f32,
}

impl Slide {
    /// Whether the list should be open: Held follows the key, Toggle flips on each new press.
    pub fn wanted(&mut self, toggle: bool, key_held: bool) -> bool {
        let pressed = key_held && !self.was_held;
        self.was_held = key_held;
        if !toggle {
            self.toggled = false;
            return key_held;
        }
        if pressed {
            self.toggled = !self.toggled;
        }
        self.toggled
    }

    /// Moves the slide `dt` seconds toward open or shut and returns how far open the list is in percent. Without
    /// `animate`, or with no time to take, it snaps.
    pub fn step(&mut self, wanted: bool, dt: f64, milliseconds: f32, animate: bool) -> u8 {
        let target = if wanted { 1.0 } else { 0.0 };
        if !animate || milliseconds < 1.0 {
            self.progress = target;
        } else {
            let travel = (dt as f32 * 1000.0 / milliseconds).max(0.0);
            self.progress = if wanted { (self.progress + travel).min(1.0) } else { (self.progress - travel).max(0.0) };
        }
        (ease(self.progress) * 100.0).round() as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(name: &str, local: bool) -> roster::Row {
        roster::Row { name: name.into(), local }
    }

    #[test]
    fn players_fill_columns_of_twenty() {
        assert_eq!(layout(0), (0, 0));
        assert_eq!(layout(1), (1, 1));
        assert_eq!(layout(20), (1, 20));
        assert_eq!(layout(21), (2, 11), "a second column splits them evenly");
        assert_eq!(layout(80), (4, 20));
        assert_eq!(layout(500), (4, 20), "never more than eighty");
    }

    #[test]
    fn the_list_keeps_the_servers_order_and_puts_me_first_on_request() {
        let players = [player("A", false), player("Me", true), player("B", false), player("C", false)];
        assert_eq!(pick(&players, false, 10), [0, 1, 2, 3]);
        assert_eq!(pick(&players, true, 10), [1, 0, 2, 3], "only the local player moves");
        assert_eq!(pick(&players, true, 2), [1, 0], "the limit counts from the top");
        assert_eq!(pick(&players, false, 0), [0], "a limit of nothing still lists one");
    }

    #[test]
    fn pings_take_oneclients_colours() {
        let colour = |ms| {
            let [r, g, b, _] = ping_colour(ms).map(|channel| (channel * 255.0).round() as u32);
            [r, g, b]
        };
        assert_eq!(colour(0), [0x55, 0xFF, 0x55]);
        assert_eq!(colour(75), [0x55, 0xFF, 0x55]);
        assert_eq!(colour(76), [0x00, 0xAA, 0x00]);
        assert_eq!(colour(200), [0xFF, 0xFF, 0x55]);
        assert_eq!(colour(250), [0xFF, 0xAA, 0x00]);
        assert_eq!(colour(400), [0xFF, 0x55, 0x55]);
        assert_eq!(colour(401), [0xAA, 0x00, 0x00]);
    }

    #[test]
    fn held_mode_follows_the_key_and_toggle_mode_flips_on_each_press() {
        let mut held = Slide::default();
        assert!(!held.wanted(false, false));
        assert!(held.wanted(false, true) && held.wanted(false, true));
        assert!(!held.wanted(false, false));
        let mut toggle = Slide::default();
        assert!(!toggle.wanted(true, false));
        assert!(toggle.wanted(true, true), "a press opens it");
        assert!(toggle.wanted(true, true), "holding does not flip it again");
        assert!(toggle.wanted(true, false), "letting go leaves it open");
        assert!(!toggle.wanted(true, true), "the next press shuts it");
        assert!(!toggle.wanted(true, false));
    }

    #[test]
    fn the_slide_takes_its_time_and_snaps_without_animation() {
        let mut slide = Slide::default();
        assert_eq!(slide.step(true, 0.1, 400.0, true), (ease(0.25) * 100.0).round() as u8);
        assert!(slide.step(true, 0.1, 400.0, true) > 50, "eased, so it covers most of the way early");
        assert_eq!(slide.step(true, 1.0, 400.0, true), 100);
        assert_eq!(slide.step(false, 0.4, 400.0, true), 0, "shutting takes as long as opening");
        assert_eq!(slide.step(true, 0.0, 400.0, false), 100, "no animation snaps open");
        assert_eq!(slide.step(false, 0.0, 400.0, false), 0);
        assert_eq!(slide.step(true, 0.0, 0.0, true), 100, "an animation of no time snaps too");
    }

    #[test]
    fn a_list_with_no_rows_or_no_opening_is_not_shown() {
        let row = Row { name: "A".into(), ..Row::default() };
        assert!(!View::default().shown());
        assert!(!View { rows: vec![row.clone()], open: 0 }.shown());
        assert!(View { rows: vec![row], open: 40 }.shown());
    }
}
