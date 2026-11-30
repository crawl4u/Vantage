//! The player list as the native client hands it to Vantage, and Vantage's request to hide the game's own.
//!
//! The client writes the rows and whether the list key is down before each frame; the Tab List reads them
//! and says whether the game's own list should stay out of the way. Both sides run on the same thread, so
//! the mailbox is thread-local. A WebAssembly build has no client behind it and always sees an empty list.

use std::cell::{Cell, RefCell};

/// One player in the server's list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// The name the list shows.
    pub name: String,
    /// Whether this is the local player.
    pub local: bool,
}

thread_local! {
    static ROWS: RefCell<Vec<Row>> = const { RefCell::new(Vec::new()) };
    static HELD: Cell<bool> = const { Cell::new(false) };
    static HIDE_NATIVE: Cell<bool> = const { Cell::new(false) };
    static HEADS: Cell<Option<bool>> = const { Cell::new(None) };
}

/// The client's side: the rows of the server's player list, in the server's order.
pub fn publish(rows: Vec<Row>, key_held: bool) {
    ROWS.with(|slot| {
        let mut slot = slot.borrow_mut();
        if *slot != rows {
            *slot = rows;
        }
    });
    HELD.with(|held| held.set(key_held));
}

/// The rows of the server's player list, in the server's order.
#[must_use]
pub fn rows() -> Vec<Row> {
    ROWS.with(|slot| slot.borrow().clone())
}

/// Whether the player's list key is down this frame.
#[must_use]
pub fn key_held() -> bool {
    HELD.with(Cell::get)
}

/// The Tab List's side: whether the game's own list should be kept off the screen.
pub fn hide_native_list(hide: bool) {
    HIDE_NATIVE.with(|slot| slot.set(hide));
}

/// The Tab List's side: whether it draws the players' heads, and with their hat layer. `None` when it draws none.
pub fn want_heads(wanted: Option<bool>) {
    HEADS.with(|slot| slot.set(wanted));
}

/// The client's side: what the Tab List asked of the players' heads; see [`want_heads`].
#[must_use]
pub fn heads_wanted() -> Option<bool> {
    HEADS.with(Cell::get)
}

/// The client's side: whether Vantage asked for the game's own list to be hidden.
#[must_use]
pub fn native_list_hidden() -> bool {
    HIDE_NATIVE.with(Cell::get)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_publishes_rows_and_the_key_and_vantage_asks_to_hide_the_list() {
        publish(vec![Row { name: "Alex".into(), local: true }, Row { name: "Sam".into(), local: false }], true);
        assert_eq!(rows().len(), 2);
        assert!(rows()[0].local && key_held());
        publish(Vec::new(), false);
        assert!(rows().is_empty() && !key_held());
        assert!(!native_list_hidden());
        hide_native_list(true);
        assert!(native_list_hidden());
        hide_native_list(false);
    }
}
