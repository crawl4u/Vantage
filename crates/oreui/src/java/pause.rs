//! The Java-style pause menu, laid out as Java Edition lays its game menu out: the title 40 Java
//! pixels down and the buttons in 24-pixel rows from a quarter of the height plus 8, the first and
//! last 204 pixels wide and the rows between in pairs 98 pixels wide or four 48 wide. Java's rows
//! for advancements, statistics and the icon links hold what this client has instead: achievements,
//! friends and inbox, then account, mods, Discord and updates, with the options below them. The
//! wardrobe, which Java has no place for, sits in the left margin as on the title. The world shows
//! dimmed behind it.

use launcher::menu::{
    MenuAction, MenuScreen, MenuView, settings_options::menu_style::MenuStyle, settings_sections::SettingSection,
};
use ui_engine::engine::screen::PaintError;

use super::{button, home, unit};
use crate::{CharacterPreview, focus, paint::Canvas, theme::TEXT};

/// Sizes in Java pixels.
const FULL: f32 = 204.0;
const HALF: f32 = 98.0;
const HEIGHT: f32 = 20.0;
const STEP: f32 = 24.0;
/// Space between the two buttons of a pair, and between those of the row of four.
const PAIR_GAP: f32 = 8.0;
const FOUR_GAP: f32 = 4.0;
const QUARTER: f32 = 48.0;
/// The wardrobe button's width and its distance from the window's edge.
const SIDE_WIDTH: f32 = 56.0;
const EDGE: f32 = 2.0;
/// Where the title's text starts, and how tall Java's text is.
const TITLE_TOP: f32 = 40.0;
const TEXT_HEIGHT: f32 = 8.0;
/// The Vantage style shows the character as a bust that fades out at the waist and turns, as OneClient does, `BUST`
/// Java pixels tall; the picture it is cut from is taller by `BUST_PICTURE` and starts `BUST_RISE` higher, so only the
/// upper body shows.
const BUST: f32 = 56.0;
const BUST_PICTURE: f32 = 1.82;
const BUST_RISE: f32 = 4.0;
/// Space between the bust and the button under it.
const BUST_GAP: f32 = 4.0;
/// The darkening of the world behind the menu, as Java's pause background.
const DIM: [u8; 4] = [16, 16, 16, 200];

type Rect = [f32; 4];

/// Where every control sits for a window `width` by `height` Java pixels.
struct Layout {
    title: Rect,
    resume: Rect,
    achievements: Rect,
    friends: Rect,
    inbox: Rect,
    links: [Rect; 4],
    options: Rect,
    quit: Rect,
    /// The Skin Presets button under the character, and where the character stands.
    wardrobe: Rect,
    character: Rect,
    /// The Vantage style's Social button, under the Skins button, and its bust: the part of the picture that shows and
    /// the whole picture it is cut from.
    social: Rect,
    bust: Rect,
    bust_picture: Rect,
}

impl Layout {
    fn new(width: f32, height: f32) -> Self {
        let centre = (width / 2.0).floor();
        let top = (height / 4.0).floor() + 8.0;
        let rect = |x: f32, row: f32, w: f32| {
            let y = top + STEP * row;
            [x, y, x + w, y + HEIGHT]
        };
        let left = centre - FULL / 2.0;
        let pair = |row: f32| {
            (
                rect(centre - PAIR_GAP / 2.0 - HALF, row, HALF),
                rect(centre + PAIR_GAP / 2.0, row, HALF),
            )
        };
        let (friends, inbox) = pair(2.0);
        let stage = centre + FULL / 2.0 + 8.0;
        let stage_width = (width - EDGE - stage).clamp(0.0, SIDE_WIDTH);
        Self {
            title: [0.0, TITLE_TOP, width, TITLE_TOP + TEXT_HEIGHT],
            resume: rect(left, 0.0, FULL),
            achievements: rect(left, 1.0, FULL),
            friends,
            inbox,
            links: [0.0, 1.0, 2.0, 3.0]
                .map(|k| rect(left + k * (QUARTER + FOUR_GAP), 3.0, QUARTER)),
            options: rect(left, 4.0, FULL),
            quit: rect(left, 5.0, FULL),
            wardrobe: rect(stage, 4.0, stage_width),
            character: [stage, top, stage + stage_width, top + STEP * 3.5],
            social: rect(stage, 5.0, stage_width),
            bust: {
                let bottom = top + STEP * 4.0 - BUST_GAP;
                [stage, bottom - BUST, stage + stage_width, bottom]
            },
            bust_picture: {
                let bottom = top + STEP * 4.0 - BUST_GAP;
                [stage, bottom - BUST - BUST_RISE, stage + stage_width, bottom - BUST - BUST_RISE + BUST * BUST_PICTURE]
            },
        }
    }
}

/// Draws the Java pause menu.
pub(crate) fn draw(
    canvas: &mut Canvas<'_>,
    view: &MenuView,
    size: [f32; 2],
) -> Result<Option<CharacterPreview>, PaintError> {
    let unit = unit(view, canvas, size);
    let layout = Layout::new((size[0] / unit).ceil(), (size[1] / unit).ceil());
    let px = |rect: Rect| rect.map(|value| value * unit);
    canvas.fill([0.0, 0.0, size[0], size[1]], DIM)?;
    let screen =
        canvas.begin_focus_region(focus::SCREEN, [0.0, 0.0, size[0], size[1]], None, true)?;
    canvas.focus_delegate(Some(MenuAction::PauseResume), None);
    button::label_centred(canvas, "Game Menu", px(layout.title), unit, TEXT)?;
    let go = MenuAction::Navigate;
    let section =
        |section: SettingSection| MenuAction::OpenSettingsSection(section.definition().index);
    // Accounts cannot be switched during a session, so the button opens the Account settings.
    for (rect, label, action) in [
        (layout.resume, "Back to Game", MenuAction::PauseResume),
        (layout.achievements, "Achievements", go(MenuScreen::Profile)),
        (layout.friends, "Friends", go(MenuScreen::Friends)),
        (layout.inbox, "Inbox", go(MenuScreen::Inbox)),
        (layout.links[0], "Account", section(SettingSection::Account)),
        (layout.links[1], "Mods", section(SettingSection::Mods)),
        (layout.links[2], "Discord", section(SettingSection::Discord)),
        (layout.links[3], "Updates", section(SettingSection::Updates)),
        (layout.options, "Options", MenuAction::PauseSettings),
        (
            layout.quit,
            "Save and Quit to Title",
            MenuAction::PauseDisconnect,
        ),
    ] {
        button::draw(canvas, view, px(rect), label, Some(action), unit)?;
    }
    let wardrobe = px(layout.wardrobe);
    let label = home::fit(
        &["Skin Presets".to_owned(), "Skins".to_owned()],
        false,
        layout.wardrobe[2] - layout.wardrobe[0] - 6.0,
    );
    if wardrobe[2] - wardrobe[0] > 8.0 * unit {
        button::draw(
            canvas,
            view,
            wardrobe,
            &label,
            Some(go(MenuScreen::DressingRoom)),
            unit,
        )?;
    }
    // The Vantage style keeps the Java menu and gives the character OneClient's turning, fading bust with Skins and
    // Social under it.
    let vantage = view.settings_options.menu_style() == MenuStyle::Vantage;
    if vantage && wardrobe[2] - wardrobe[0] > 8.0 * unit {
        button::draw(canvas, view, px(layout.social), "Social", Some(go(MenuScreen::Social)), unit)?;
    }
    home::button_toggle(canvas, view, size, unit)?;
    canvas.end_focus_region(screen);
    if vantage {
        let (bust, picture) = (px(layout.bust), px(layout.bust_picture));
        return Ok((bust[2] - bust[0] > 8.0 * unit).then_some(CharacterPreview {
            control: picture,
            clip: bust,
        }));
    }
    let stage = px(layout.character);
    Ok(
        (stage[2] - stage[0] > 8.0 * unit).then_some(CharacterPreview {
            control: stage,
            clip: stage,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bust_stands_above_skins_and_social_sits_under_it_in_java_pixels() {
        for [width, height] in [[320.0, 240.0], [427.0, 240.0], [640.0, 360.0]] {
            let layout = Layout::new(width, height);
            assert_eq!(layout.wardrobe[0], layout.social[0], "Social lines up under Skins");
            assert_eq!(layout.social[1], layout.wardrobe[1] + STEP, "one row under it, level with Save and Quit");
            assert_eq!(layout.social[1], layout.quit[1]);
            assert!(layout.bust[3] < layout.wardrobe[1], "the bust ends above Skins");
            assert_eq!(layout.bust[3] - layout.bust[1], BUST, "the bust is a fixed number of Java pixels tall");
            let picture = layout.bust_picture;
            assert!(picture[1] < layout.bust[1] && picture[3] > layout.bust[3], "the picture is taller than the bust cut from it");
            assert_eq!([picture[0], picture[2]], [layout.bust[0], layout.bust[2]]);
            assert!(layout.bust[1] > layout.title[3], "the bust clears the title");
        }
    }
}
