use bevy::{
    prelude::{DetectChangesMut, Local, Query, Res, ResMut, With},
    window::{PrimaryWindow, Window},
};
use client_shell::menu::MenuRuntime;
use client_shell::ui_resources::{UiPresentationResource, UiRuntimeResource};
use launcher::menu::settings_options::{SettingId, menu_style::MenuStyle};
use render_model::panorama::{launcher_faces, launcher_view, overlay_tint};
use render_scene::PanoramaScene;
use std::{sync::Arc, time::Instant};
/// How long the blur takes to fade in or out.
const BLUR_FADE_SECONDS: f32 = 0.6;

/// How far the Vantage menus blur the panorama (clip-space units) and how dark it dims it.
const TITLE_BLUR: f32 = 0.05;
const TITLE_DIM: f32 = 0.22;

/// Uploads each carrier once and keeps its GPU faces ready for returning to the menu.
/// Uploaded CPU pixels are released; in-world Settings retains the game beneath it.
#[allow(
    clippy::too_many_arguments,
    reason = "Bevy system parameters: the screen state the panorama follows"
)]
pub(crate) fn drive_menu_panorama(
    player_runtime: bevy::prelude::Res<client_state::PlayerRuntime>,
    presentation: Res<UiPresentationResource>,
    runtime: Option<Res<UiRuntimeResource>>,
    menu: Option<Res<MenuRuntime>>,
    packs: Option<Res<crate::runtime::network::PackReload>>,
    scene: Option<ResMut<PanoramaScene>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut state: Local<Option<PanoramaState>>,
) {
    let Some(mut scene) = scene else {
        return;
    };
    // The scene is extracted whenever it counts as changed, so it is marked only when what it
    // publishes differs; an unchanged in-world frame rewrites nothing.
    let before = scene.clone();
    follow_screen(
        scene.bypass_change_detection(),
        &player_runtime,
        &presentation,
        runtime.as_deref(),
        menu.as_deref(),
        packs.as_deref(),
        &windows,
        &mut state,
    );
    if !scene.publishes_same(&before) {
        scene.set_changed();
    }
}

/// Updates the panorama for the current screen: faces for a new carrier, visibility and view.
fn follow_screen(
    scene: &mut PanoramaScene,
    player_runtime: &client_state::PlayerRuntime,
    presentation: &UiPresentationResource,
    runtime: Option<&UiRuntimeResource>,
    menu: Option<&MenuRuntime>,
    packs: Option<&crate::runtime::network::PackReload>,
    windows: &Query<&Window, With<PrimaryWindow>>,
    state: &mut Option<PanoramaState>,
) {
    let leave = bridge::leave_profile::LeaveProfile::pending_presentation();
    let _section = leave.section_once("menu_background");
    #[cfg(feature = "tracy")]
    let _span = bevy::log::info_span!("menu.background").entered();
    // The renderer keeps the faces on the GPU; their pixels are only needed until then.
    scene.release_uploaded_faces();
    let renders_game = client_shell::screen_policy::renders_game(
        player_runtime,
        runtime.map(|runtime| &runtime.0),
        menu,
        Some(&presentation.0),
    );
    scene.set_game_visible(renders_game);
    let Some(assets) = presentation.ui_assets() else {
        scene.show(None);
        return;
    };
    // The Java style shows Java's own panorama, read from the player's Java install, when it is
    // cached; the Bedrock style, and a Java style without the cache, show the pack's.
    let java_style = menu.as_deref().is_some_and(|menu| {
        menu.settings_snapshot().0.menu_style().java_screens()
    });
    let stack = packs.map(|packs| packs.global_stack().clone());
    let faces = |java: bool| {
        java.then(|| java_faces(stack.as_ref()))
            .flatten()
            .or_else(|| launcher_faces(assets))
            .map(Arc::new)
    };
    if state.as_ref().is_none_or(|state| !state.is_source(assets)) {
        let seconds = state.as_ref().map_or(0.0, |state| state.seconds);
        let previous_blur = state.as_ref().map_or(0.0, |state| state.blur);
        let previous = state.replace(PanoramaState {
            source: assets.clone(),
            last: Instant::now(),
            seconds,
            tint: overlay_tint(assets),
            java_style,
            packs: stack.clone(),
            blur: previous_blur,
        });
        if let Some(previous) = previous {
            client_runtime::session::release_off_frame(previous);
        }
        scene.set_faces(faces(java_style));
    } else if let Some(state) = state.as_mut().filter(|state| {
        // Java's panorama follows the selected packs, so a change of pack reloads it too.
        state.java_style != java_style
            || (java_style && !same_stack(state.packs.as_ref(), stack.as_ref()))
    }) {
        state.java_style = java_style;
        state.packs = stack.clone();
        scene.set_faces(faces(java_style));
    }
    let shown = presentation
        .loading_stage()
        .is_some_and(ui::LoadingStage::is_world_entry)
        || menu.is_some_and(MenuRuntime::uses_panorama);
    let aspect = windows
        .iter()
        .next()
        .map(|window| window.width() / window.height().max(1.0))
        .unwrap_or(16.0 / 9.0);
    let Some(state) = state.as_mut() else {
        return;
    };
    let now = Instant::now();
    let speed = menu.map_or(1.0, |menu| {
        menu.settings_snapshot().0.value(SettingId::PanoramaSpeed) as f32 / 100.0
    });
    let elapsed = now.duration_since(state.last).as_secs_f32();
    state.seconds += elapsed * speed;
    state.last = now;
    let has_faces = scene.has_faces();
    // Every Vantage-style menu sits over a blurred, dimmed panorama so its controls read clearly; the blur fades in
    // when a menu opens and out when the style changes.
    let vantage = menu
        .as_deref()
        .is_some_and(|menu| menu.settings_snapshot().0.menu_style() == MenuStyle::Vantage);
    let wanted = if vantage && shown { 1.0 } else { 0.0 };
    let step = elapsed / BLUR_FADE_SECONDS;
    state.blur = if state.blur < wanted { (state.blur + step).min(wanted) } else { (state.blur - step).max(wanted) };
    let blur = state.blur;
    scene.show((shown && has_faces).then(|| {
        let mut view = launcher_view(state.seconds, aspect, state.tint);
        if blur > 0.0 {
            // Eased, so the picture softens quickly at first and settles.
            let eased = 1.0 - (1.0 - blur).powi(2);
            view.blur = TITLE_BLUR * eased;
            let dim = view.tint[3] + (view.tint[3].max(TITLE_DIM) - view.tint[3]) * eased;
            view.tint = [view.tint[0] * (1.0 - eased), view.tint[1] * (1.0 - eased), view.tint[2] * (1.0 - eased), dim];
        }
        view
    }));
}

/// Retains the carrier owner so its shared file identity cannot be reused while cached.
pub(crate) struct PanoramaState {
    source: assets::RuntimeUiAssets,
    last: Instant,
    seconds: f32,
    tint: [f32; 4],
    /// Whether the faces were last chosen for the Java menu style.
    java_style: bool,
    /// The resource packs the Java panorama was last read with.
    packs: Option<Arc<resource_pack::ValidatedPackStack>>,
    /// How far the Vantage menus' blur has faded in, from 0 (sharp) to 1.
    blur: f32,
}

fn same_stack(
    left: Option<&Arc<resource_pack::ValidatedPackStack>>,
    right: Option<&Arc<resource_pack::ValidatedPackStack>>,
) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
        (None, None) => true,
        _ => false,
    }
}

/// Java's title panorama: the selected packs' faces, else those cached from the player's Java
/// install, none without either.
fn java_faces(
    stack: Option<&Arc<resource_pack::ValidatedPackStack>>,
) -> Option<render_model::PanoramaFaces> {
    let view = stack.map(|stack| resource_pack::LayeredPackView::new(stack.clone()));
    let cache = super::java_ui::cache_dir();
    render_model::panorama::decode_faces(|face| {
        let path = java_resource_pack::menu_files::PANORAMA_FACES[face];
        view.as_ref()
            .and_then(|view| super::java_ui::read_from_packs(view, path))
            .or_else(|| std::fs::read(cache.as_ref()?.join(path)).ok())
    })
}

impl PanoramaState {
    /// Cloned views share the same file backing; a replacement carrier invalidates the faces.
    fn is_source(&self, assets: &assets::RuntimeUiAssets) -> bool {
        std::ptr::eq(self.source.ui_files(), assets.ui_files())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use assets::{RuntimeUiAssets, UiAtlasPage, UiFile};
    use bevy::prelude::*;
    use client_ui::ui_runtime::presentation::UiPresentationRuntime;

    /// Builds an original one-pixel panorama without installed game carriers or file overrides.
    fn panorama_presentation() -> UiPresentationRuntime {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(1, 1, image::Rgba([17, 42, 91, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let mut files = vec![
            UiFile {
                path: "ui/_global_variables.json".into(),
                bytes: b"{}".as_slice().into(),
            },
            UiFile {
                path: "ui/_ui_defs.json".into(),
                bytes: br#"{"ui_defs":[]}"#.as_slice().into(),
            },
        ];
        files.extend((0..6).map(|index| UiFile {
            path: format!("textures/ui/panorama_{index}.png").into(),
            bytes: png.get_ref().clone().into(),
        }));
        files.sort_by(|left, right| left.path.cmp(&right.path));
        let page = UiAtlasPage {
            width: 1,
            height: 1,
            rgba8: vec![255; 4].into(),
        };
        let bytes = assets::encode_ui_catalog([1; 32], &[page], &[], &[], &files).unwrap();
        let mut presentation =
            UiPresentationRuntime::new(ui_engine::test_support::fixture_font()).unwrap();
        presentation
            .enable_json_ui(Arc::new(RuntimeUiAssets::decode(&bytes).unwrap()))
            .unwrap();
        presentation
    }

    /// A menu-world-menu round trip must reuse its warm GPU faces and release CPU pixels.
    #[test]
    fn leaving_reuses_the_uploaded_menu_panorama_without_decoding_or_uploading_faces() {
        let mut app = App::new();
        let mut menu = MenuRuntime::new(true, 2, "Player".into());
        client_shell::menu::test_support::suppress_catalog(&mut menu);
        app.insert_resource(menu)
            .insert_resource(client_state::PlayerRuntime(player_state::PlayerState::new(
                1,
            )))
            .insert_resource(UiPresentationResource(panorama_presentation()))
            .init_resource::<PanoramaScene>()
            .add_systems(Update, drive_menu_panorama);
        app.update();
        let warm = app.world().resource::<PanoramaScene>().faces_revision;
        app.world().resource::<PanoramaScene>().mark_uploaded(warm);
        app.world_mut().resource_mut::<MenuRuntime>().show_world();
        app.update();
        assert!(app.world().resource::<PanoramaScene>().game_visible());
        assert!(
            app.world().resource::<PanoramaScene>().faces.is_none(),
            "uploaded CPU pixels should be released"
        );
        app.world_mut()
            .resource_mut::<MenuRuntime>()
            .show_after_disconnect();
        app.update();
        let scene = app.world().resource::<PanoramaScene>();
        assert!(scene.view.is_some());
        assert_eq!(
            scene.faces_revision, warm,
            "leaving must not invalidate the warm texture or request another upload"
        );
        assert!(
            scene.faces.is_none(),
            "leaving must not decode the faces again"
        );
    }

    /// The scene is extracted whenever it counts as changed, so steady in-world frames must not
    /// mark it.
    #[test]
    fn steady_in_world_frames_leave_the_scene_unchanged() {
        #[derive(Resource, Default)]
        struct Seen(Vec<bool>);
        let mut app = App::new();
        let mut menu = MenuRuntime::new(true, 2, "Player".into());
        client_shell::menu::test_support::suppress_catalog(&mut menu);
        app.insert_resource(menu)
            .insert_resource(client_state::PlayerRuntime(player_state::PlayerState::new(
                1,
            )))
            .insert_resource(UiPresentationResource(panorama_presentation()))
            .init_resource::<PanoramaScene>()
            .init_resource::<Seen>()
            .add_systems(
                Update,
                (
                    drive_menu_panorama,
                    |scene: Res<PanoramaScene>, mut seen: ResMut<Seen>| {
                        seen.0.push(scene.is_changed());
                    },
                )
                    .chain(),
            );
        app.update();
        let warm = app.world().resource::<PanoramaScene>().faces_revision;
        app.world().resource::<PanoramaScene>().mark_uploaded(warm);
        app.world_mut().resource_mut::<MenuRuntime>().show_world();
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(
            app.world().resource::<Seen>().0,
            [true, true, false, false, false],
            "entering the world releases the pixels once; later frames publish nothing new"
        );
    }
}
