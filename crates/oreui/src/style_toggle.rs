//! The small square button that switches the menus between the styles, in the same top right spot on every style's home
//! and pause screens so it works from the start menu and in game.

use launcher::menu::MenuView;
use ui_engine::engine::screen::PaintError;

use super::paint::Canvas;

/// Draws the toggle in the top right corner of a `size` screen.
pub(super) fn draw(
    canvas: &mut Canvas<'_>,
    view: &MenuView,
    size: [f32; 2],
) -> Result<(), PaintError> {
    super::vantage_home::draw_style_square(canvas, view, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review_tests::paint;
    use launcher::menu::{MenuAction, settings_options::{SettingId, menu_style::MenuStyle}};
    use std::sync::Arc;

    fn toggle_hit(view: &MenuView, size: [f32; 2]) -> (MenuAction, [f32; 4]) {
        let (_, hits, _) = paint(Default::default(), |c| draw(c, view, size).unwrap());
        let (action, bounds) = hits
            .into_iter()
            .find(|(action, _)| matches!(action, MenuAction::SettingsOption(..)))
            .expect("the style toggle is drawn");
        (
            action,
            [
                bounds.min().x(),
                bounds.min().y(),
                bounds.max().x(),
                bounds.max().y(),
            ],
        )
    }

    #[test]
    fn the_toggle_switches_to_the_other_style_and_stays_on_screen() {
        let size = [1280.0, 720.0];
        let mut view = MenuView::new(true, "Fixture".into());
        let index = SettingId::MenuStyle.index() as u16;
        // A new install starts on Vantage; this is the Bedrock screen, so it starts there.
        let options = Arc::make_mut(&mut view.settings_options);
        assert!(options.set(index.into(), MenuStyle::Bedrock.value()));
        let (action, bounds) = toggle_hit(&view, size);
        assert_eq!(
            action,
            MenuAction::SettingsOption(index, MenuStyle::Java.value())
        );
        assert!(
            bounds[0] >= 0.0 && bounds[2] <= size[0] && bounds[1] >= 0.0 && bounds[3] <= size[1]
        );

        let options = Arc::make_mut(&mut view.settings_options);
        assert!(options.set(index.into(), MenuStyle::Java.value()));
        let (action, _) = toggle_hit(&view, size);
        // From Java the style button goes on to Vantage, and from Vantage back to Bedrock.
        assert_eq!(
            action,
            MenuAction::SettingsOption(index, MenuStyle::Vantage.value())
        );
    }
}
