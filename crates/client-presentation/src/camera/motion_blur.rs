//! Publishes camera-only exposure alongside the resolved camera pose.

use bevy::{prelude::*, render::render_resource::TextureUsages};
use render_scene::{CameraMotionBlur, FrameBlend};
use semantic_input::PerspectiveMode;

use super::{CameraRig, CameraSettingsAuthority, FlyCamera, ServerCameraView};
use crate::local_player::LocalViewPose;

#[derive(Clone, Copy, PartialEq)]
struct CameraAnchor {
    player: u64,
    server: u64,
    perspective: PerspectiveMode,
    rig: Option<CameraRig>,
    death_rotation: Option<Quat>,
}

/// A shutter angle a mod asks for, in degrees: the share of the previous frame kept in the picture, as a fraction of a
/// full turn. It blends whole frames, so the hand and held item are blurred with the rest of the scene.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq)]
pub struct ModMotionBlur {
    pub shutter_degrees: Option<f32>,
}

/// How many reference frames of exposure a full-strength request averages. Above one, full strength still reads as
/// blur at high frame rates, where a single reference frame spans only a few rendered frames.
const FULL_STRENGTH_FRAMES: f32 = 1.6;

/// How long the shutter stays open for a requested shutter angle: a full turn is [`FULL_STRENGTH_FRAMES`] frames of
/// exposure at the reference frame rate.
pub fn exposure_seconds(degrees: f32) -> f32 {
    degrees.clamp(0.0, 360.0) / 360.0 * FULL_STRENGTH_FRAMES / ui::MOTION_BLUR_REFERENCE_FPS
}

/// Taps along the streak when a mod's blur is carried by the velocity blur: enough that a fast swing smears evenly.
const MOD_VELOCITY_SAMPLES: u32 = 24;

/// How much of a mod's blur the velocity blur supplies: all of it when frames are as long as the exposure or longer
/// (there are no frames in between to average), none once several frames fit in it, a smooth hand-over between.
pub fn velocity_share(exposure_seconds: f32, frame_seconds: f32) -> f32 {
    if exposure_seconds <= 0.0 || frame_seconds <= 0.0 {
        return 0.0;
    }
    let frames_in_exposure = exposure_seconds / frame_seconds;
    let t = ((frames_in_exposure - 1.0) / 2.0).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// Tracks the camera anchors consumed by the rendered pose, independently of gameplay prediction.
#[derive(Default)]
pub struct MotionBlurHistory {
    previous: Option<CameraAnchor>,
    epoch: u64,
    /// The recent frame time, smoothed so the hand-over between the two blurs does not flicker.
    frame_seconds: f32,
}

/// Only the world camera receives exposure; viewmodel and UI cameras keep their own unfiltered passes.
pub fn apply_camera_motion_blur(
    mut commands: Commands,
    settings: Res<CameraSettingsAuthority>,
    requested: Option<Res<ModMotionBlur>>,
    view: Res<LocalViewPose>,
    server: Res<ServerCameraView>,
    time: Option<Res<Time<Real>>>,
    mut history: Local<MotionBlurHistory>,
    mut cameras: Query<(Entity, &mut Camera3d, Option<&mut CameraMotionBlur>, Option<&mut FrameBlend>), With<FlyCamera>>,
) {
    let quality = settings.motion_blur();
    let asked = requested.as_deref().and_then(|r| r.shutter_degrees).filter(|degrees| degrees.is_finite() && *degrees > 0.0);
    if quality == ui::MotionBlurQuality::Off && asked.is_none() {
        history.previous = None;
        for (entity, _, blur, frame) in &mut cameras {
            if blur.is_some() {
                commands.entity(entity).remove::<CameraMotionBlur>();
            }
            if frame.is_some() {
                commands.entity(entity).remove::<FrameBlend>();
            }
        }
        return;
    }
    let anchor = CameraAnchor {
        player: view.camera_reanchor_epoch(),
        server: server.camera_reanchor_epoch(),
        perspective: settings.perspective(),
        rig: settings.rig(),
        death_rotation: settings.death_rotation(),
    };
    let reanchored = history.previous != Some(anchor);
    if reanchored {
        history.epoch = history.epoch.wrapping_add(1);
        history.previous = Some(anchor);
    }
    let delta_seconds = time.as_ref().map_or(0.0, |time| time.delta_secs());
    if delta_seconds > 0.0 {
        let recent = if history.frame_seconds > 0.0 { history.frame_seconds } else { delta_seconds };
        history.frame_seconds = recent + (delta_seconds.min(0.25) - recent) * 0.1;
    }
    // A mod's blur falls back on the velocity blur while frames are too slow to average.
    let mod_velocity = asked.map_or(0.0, |degrees| {
        let exposure = exposure_seconds(degrees);
        let share = velocity_share(exposure, history.frame_seconds);
        if share < 0.02 { 0.0 } else { exposure * share }
    });
    let velocity_exposure = (quality.shutter_angle_degrees() / 360.0 / ui::MOTION_BLUR_REFERENCE_FPS).max(mod_velocity);
    let velocity_on = quality != ui::MotionBlurQuality::Off || mod_velocity > 0.0;
    let sampling = if quality == ui::MotionBlurQuality::Off { ui::MotionBlurQuality::Medium } else { quality };
    let frame_blend = asked.map(|degrees| FrameBlend {
        exposure_seconds: exposure_seconds(degrees),
        delta_seconds,
        reset_epoch: history.epoch,
    });
    for (entity, mut camera, blur, frame) in &mut cameras {
        if !velocity_on {
            if blur.is_some() {
                commands.entity(entity).remove::<CameraMotionBlur>();
            }
        } else {
            let usage = TextureUsages::from(camera.depth_texture_usages);
            if !usage.contains(TextureUsages::TEXTURE_BINDING) {
                camera.depth_texture_usages = (usage | TextureUsages::TEXTURE_BINDING).into();
            }
            let desired = CameraMotionBlur {
                exposure_seconds: if reanchored || blur.is_none() { 0.0 } else { velocity_exposure },
                samples: if mod_velocity > 0.0 { sampling.sample_count().max(MOD_VELOCITY_SAMPLES) } else { sampling.sample_count() },
                reset_epoch: history.epoch,
                delta_seconds,
            };
            if let Some(mut blur) = blur {
                if *blur != desired {
                    *blur = desired;
                }
            } else {
                commands.entity(entity).insert(desired);
            }
        }
        match (frame, frame_blend) {
            (Some(mut frame), Some(desired)) => {
                if *frame != desired {
                    *frame = desired;
                }
            }
            (None, Some(desired)) => {
                commands.entity(entity).insert(desired);
            }
            (Some(_), None) => {
                commands.entity(entity).remove::<FrameBlend>();
            }
            (None, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<CameraSettingsAuthority>()
            .init_resource::<LocalViewPose>()
            .init_resource::<ServerCameraView>()
            .init_resource::<Time<Real>>()
            .add_systems(PostUpdate, apply_camera_motion_blur);
        let entity = app
            .world_mut()
            .spawn((FlyCamera::default(), Camera3d::default()))
            .id();
        (app, entity)
    }

    fn select(app: &mut App, quality: ui::MotionBlurQuality) {
        let mut settings = ui::UserSettings::default();
        settings.video.motion_blur = quality;
        let mut authority = app.world_mut().resource_mut::<CameraSettingsAuthority>();
        let generation = authority.generation() + 1;
        authority.replace(generation, &settings).unwrap();
    }

    fn blur(app: &App, entity: Entity) -> CameraMotionBlur {
        *app.world().get::<CameraMotionBlur>(entity).unwrap()
    }

    #[test]
    fn the_velocity_blur_covers_slow_frames_and_hands_over_as_frames_get_faster() {
        let exposure = 1.0 / 60.0;
        assert_eq!(velocity_share(exposure, 1.0 / 60.0), 1.0, "one frame per exposure has nothing to average");
        assert_eq!(velocity_share(exposure, 1.0 / 240.0), 0.0, "four frames per exposure average on their own");
        let between = velocity_share(exposure, 1.0 / 120.0);
        assert!(between > 0.0 && between < 1.0, "in between the two blurs share the work");
        assert_eq!(velocity_share(0.0, 0.01), 0.0);
    }

    #[test]
    fn a_stronger_request_averages_a_longer_span_up_to_one_frame() {
        let spans: Vec<f32> = (0..=20).map(|step| exposure_seconds(step as f32 * 18.0)).collect();
        assert!(spans.windows(2).all(|pair| pair[1] > pair[0] || pair[0] == 0.0), "stronger always blurs more");
        assert_eq!(spans[0], 0.0);
        assert!(
            (spans[20] - FULL_STRENGTH_FRAMES / ui::MOTION_BLUR_REFERENCE_FPS).abs() < 1e-6,
            "full strength averages the stated span"
        );
    }

    #[test]
    fn a_mods_blur_blends_whole_frames_and_leaves_the_video_setting_alone() {
        let (mut app, camera) = app();
        app.insert_resource(ModMotionBlur { shutter_degrees: Some(180.0) });
        app.update();
        let frame = *app.world().get::<FrameBlend>(camera).expect("the mod's blur blends frames");
        assert_eq!(frame.exposure_seconds, exposure_seconds(180.0));
        assert!(app.world().get::<CameraMotionBlur>(camera).is_none(), "the velocity blur belongs to the video setting");
        app.insert_resource(ModMotionBlur { shutter_degrees: None });
        app.update();
        assert!(app.world().get::<FrameBlend>(camera).is_none());
    }

    #[test]
    fn motion_blur_defaults_off_and_attaches_only_to_the_world_camera() {
        let (mut app, world_camera) = app();
        let viewmodel = app.world_mut().spawn(Camera3d::default()).id();
        let hud = app.world_mut().spawn(Camera2d).id();
        app.update();
        assert!(app.world().get::<CameraMotionBlur>(world_camera).is_none());
        select(&mut app, ui::MotionBlurQuality::High);
        app.update();
        assert_eq!(blur(&app, world_camera).exposure_seconds, 0.0);
        app.update();
        let active = blur(&app, world_camera);
        assert_eq!(active.samples, ui::MotionBlurQuality::High.sample_count());
        assert_eq!(
            active.exposure_seconds,
            ui::MotionBlurQuality::High.shutter_angle_degrees()
                / 360.0
                / ui::MOTION_BLUR_REFERENCE_FPS
        );
        assert!(
            TextureUsages::from(
                app.world()
                    .get::<Camera3d>(world_camera)
                    .unwrap()
                    .depth_texture_usages
            )
            .contains(TextureUsages::TEXTURE_BINDING)
        );
        assert!(app.world().get::<CameraMotionBlur>(viewmodel).is_none());
        assert!(app.world().get::<CameraMotionBlur>(hud).is_none());
        select(&mut app, ui::MotionBlurQuality::Off);
        app.update();
        assert!(app.world().get::<CameraMotionBlur>(world_camera).is_none());
        select(&mut app, ui::MotionBlurQuality::Low);
        app.update();
        assert_eq!(blur(&app, world_camera).exposure_seconds, 0.0);
        assert_ne!(blur(&app, world_camera).reset_epoch, active.reset_epoch);
    }

    #[test]
    fn motion_blur_reanchor_frame_has_zero_strength_and_resumes_afterward() {
        let (mut app, camera) = app();
        select(&mut app, ui::MotionBlurQuality::Medium);
        app.update();
        app.update();
        let previous = blur(&app, camera);
        app.world_mut()
            .resource_mut::<LocalViewPose>()
            .reanchor_camera();
        app.update();
        let reanchored = blur(&app, camera);
        assert_eq!(reanchored.exposure_seconds, 0.0);
        assert_ne!(reanchored.reset_epoch, previous.reset_epoch);
        app.update();
        assert_eq!(
            blur(&app, camera).exposure_seconds,
            previous.exposure_seconds
        );
        assert_eq!(blur(&app, camera).reset_epoch, reanchored.reset_epoch);
        app.world_mut().resource_mut::<ServerCameraView>().clear();
        app.update();
        assert_eq!(blur(&app, camera).exposure_seconds, 0.0);
        assert_ne!(blur(&app, camera).reset_epoch, reanchored.reset_epoch);
    }

    #[test]
    fn motion_blur_perspective_change_resets_without_changing_the_player_pose() {
        let (mut app, camera) = app();
        select(&mut app, ui::MotionBlurQuality::Low);
        app.update();
        app.update();
        let player = *app.world().resource::<LocalViewPose>();
        app.world_mut()
            .resource_mut::<CameraSettingsAuthority>()
            .cycle_perspective();
        app.update();
        assert_eq!(blur(&app, camera).exposure_seconds, 0.0);
        assert_eq!(*app.world().resource::<LocalViewPose>(), player);
        app.update();
        assert!(blur(&app, camera).exposure_seconds > 0.0);
    }

    #[test]
    fn death_view_transitions_reset_blur_in_an_existing_third_person_view() {
        for front in [false, true] {
            let (mut app, camera) = app();
            select(&mut app, ui::MotionBlurQuality::Medium);
            let mut settings = app.world_mut().resource_mut::<CameraSettingsAuthority>();
            settings.cycle_perspective();
            if front {
                settings.cycle_perspective();
            }
            let perspective = settings.perspective();
            app.update();
            app.update();
            let previous = blur(&app, camera);
            assert!(previous.exposure_seconds > 0.0);

            for death_rotation in [Some(Quat::from_rotation_x(0.8)), None] {
                let before = blur(&app, camera);
                app.world_mut()
                    .resource_mut::<CameraSettingsAuthority>()
                    .set_death_view(death_rotation);
                app.update();
                let transition = blur(&app, camera);
                assert_eq!(transition.exposure_seconds, 0.0);
                assert_ne!(transition.reset_epoch, before.reset_epoch);
                assert_eq!(
                    app.world()
                        .resource::<CameraSettingsAuthority>()
                        .perspective(),
                    perspective
                );
                app.update();
                assert_eq!(blur(&app, camera).reset_epoch, transition.reset_epoch);
                assert_eq!(
                    blur(&app, camera).exposure_seconds,
                    previous.exposure_seconds
                );
            }
        }
    }

    #[test]
    fn motion_blur_publishes_real_frame_time_and_retains_unchanged_inputs() {
        let (mut app, camera) = app();
        select(&mut app, ui::MotionBlurQuality::Medium);
        app.update();
        for frame_time in [
            Duration::from_nanos(16_666_667),
            Duration::from_nanos(4_166_667),
        ] {
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(frame_time);
            app.update();
            assert_eq!(blur(&app, camera).delta_seconds, frame_time.as_secs_f32());
        }
        app.world_mut().clear_trackers();
        app.update();
        assert!(
            !app.world()
                .entity(camera)
                .get_ref::<CameraMotionBlur>()
                .unwrap()
                .is_changed()
        );
    }
}
