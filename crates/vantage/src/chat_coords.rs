//! Coordinates written in chat, found so each can be clicked to make a waypoint.

/// Most bytes of one clickable span (the host's limit for a chat action's text is 96).
const MAX_SPAN: usize = 96;
/// The farthest a horizontal coordinate may be: the world border of the game.
const MAX_HORIZONTAL: f64 = 30_000_000.0;
const MAX_VERTICAL: f64 = 2048.0;

/// One place a message names: the exact text that names it, and the block it points at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub text: String,
    pub pos: [i32; 3],
}

/// A number in the text: where it starts and ends and its value.
struct Number {
    start: usize,
    end: usize,
    value: f64,
}

fn numbers(text: &str) -> Vec<Number> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let at_start = bytes[i].is_ascii_digit() || (bytes[i] == b'-' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit));
        // A digit joined to a letter or another digit's run is part of a word, such as an id.
        let joined = i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'.');
        if !at_start || joined {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }
        // A number followed by letters (units, names) is not a coordinate.
        if bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
            continue;
        }
        if let Ok(value) = text[start..i].parse::<f64>() {
            out.push(Number { start, end: i, value });
        }
    }
    out
}

/// Whether the text between two numbers only separates them: spaces, commas and semicolons, and for the second and
/// third a label such as `y:` or `Z =`.
fn separates(gap: &str, label: char) -> bool {
    let trimmed = gap.trim_matches(|c: char| c == ' ' || c == ',' || c == ';');
    if trimmed.is_empty() {
        return !gap.is_empty();
    }
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else { return false };
    first.eq_ignore_ascii_case(&label) && chars.as_str().trim_matches(|c: char| c == ':' || c == '=' || c == ' ').is_empty()
}

/// Every place of three numbers in `text`: `100 64 -200`, `100, 64, -200`, `(100 64 -200)`, `x: 100 y: 64 z: -200`.
#[must_use]
pub fn find(text: &str) -> Vec<Found> {
    let nums = numbers(text);
    let mut out = Vec::new();
    let mut i = 0;
    while i + 2 < nums.len() {
        let (a, b, c) = (&nums[i], &nums[i + 1], &nums[i + 2]);
        if separates(&text[a.end..b.start], 'y') && separates(&text[b.end..c.start], 'z') {
            // A label right before the first number belongs to the span.
            let before = &text[..a.start];
            let label = before.trim_end_matches([' ', ':', '=']);
            let mut start = a.start;
            if (before.len() - label.len()) <= 2 && label.ends_with(['x', 'X']) && !label[..label.len() - 1].ends_with(|c: char| c.is_ascii_alphanumeric()) {
                start = label.len() - 1;
            }
            let span = &text[start..c.end];
            let sane = a.value.abs() <= MAX_HORIZONTAL && c.value.abs() <= MAX_HORIZONTAL && b.value.abs() <= MAX_VERTICAL;
            if sane && span.len() <= MAX_SPAN {
                out.push(Found { text: span.to_owned(), pos: [a.value.floor() as i32, b.value.floor() as i32, c.value.floor() as i32] });
                i += 3;
                continue;
            }
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> Found {
        let found = find(text);
        assert_eq!(found.len(), 1, "{text:?} -> {found:?}");
        found.into_iter().next().unwrap()
    }

    #[test]
    fn the_usual_ways_of_writing_a_place_are_found() {
        assert_eq!(one("meet at 100 64 -200 ok"), Found { text: "100 64 -200".into(), pos: [100, 64, -200] });
        assert_eq!(one("base: 100, 64, -200").pos, [100, 64, -200]);
        assert_eq!(one("(100 64 -200)").text, "100 64 -200");
        assert_eq!(one("[12.7, 70.2, -0.5]").pos, [12, 70, -1], "positions are the block they are in");
        let labelled = one("<Steve> X: 100 Y: 64 Z: -200 come");
        assert_eq!((labelled.text.as_str(), labelled.pos), ("X: 100 Y: 64 Z: -200", [100, 64, -200]));
        assert_eq!(one("x=5 y=6 z=7").pos, [5, 6, 7]);
    }

    #[test]
    fn times_ids_and_sums_are_not_places() {
        for text in ["it is 12:30:45 now", "build 1.21.4 released", "score 10 / 20 / 30", "abc123 456 789", "1 2", "I have 3 apples 4 pears 5 plums"] {
            assert!(find(text).is_empty(), "{text:?} -> {:?}", find(text));
        }
    }

    #[test]
    fn a_place_that_is_out_of_the_world_is_left_alone() {
        assert!(find("99999999 64 0").is_empty());
        assert!(find("0 99999 0").is_empty());
    }

    #[test]
    fn several_places_in_one_message_are_all_found_in_order() {
        let found = find("go 1 2 3 then 40 50 60");
        assert_eq!(found.iter().map(|f| f.pos).collect::<Vec<_>>(), [[1, 2, 3], [40, 50, 60]]);
    }
}
