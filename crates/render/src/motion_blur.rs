//! Optional exposure with depth-derived world motion and rendered actor velocities.

use render_scene::CameraMotionBlur;

pub(crate) mod actor_history;
#[cfg(test)]
mod extraction_tests;
mod footprint;
pub(crate) mod graph;
pub(crate) mod history;
mod pipeline;
mod prepare;
#[cfg(test)]
mod raster_tests;
mod resolve;
#[cfg(test)]
mod resource_tests;
mod shader;
#[cfg(test)]
mod tests;

use bevy::{
    asset::{load_internal_asset, uuid_handle},
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        sync_world::RenderEntity,
    },
};

const SHADER: Handle<Shader> = uuid_handle!("084d4ee2-222c-4990-9c05-e303b8e8081a");
const MSAA_SHADER: Handle<Shader> = uuid_handle!("935fcd71-f7d0-43b9-9b70-374366e0b3c3");

/// Installs the effect's pipelines; graph nodes and per-view allocations exist only while enabled.
/// How far the camera's own turn moved the view across the screen over the last exposure, in normalised device
/// units pointing back along its path. The first-person rig is fixed to the camera, so its blur trail needs this.
#[derive(bevy::prelude::Resource, Default, Clone, Copy)]
pub(crate) struct HandViewShift(pub bevy::math::Vec2);

/// How many rendered frames a view's blur exposure spans, the longer of its velocity blur's and a mod's frame
/// average's, which is how far back a first-person or particle blur smears a thing along its own motion. Zero
/// without a blur.
pub(crate) fn exposure_in_frames(
    velocity: Option<&CameraMotionBlur>,
    average: Option<&render_scene::FrameBlend>,
) -> f32 {
    let velocity = velocity.map_or((0.0, 0.0), |blur| (blur.exposure_seconds, blur.delta_seconds));
    let average = average.map_or((0.0, 0.0), |blend| (blend.exposure_seconds, blend.delta_seconds));
    let (exposure, frame) = if average.0 > velocity.0 { average } else { velocity };
    if exposure > 1e-5 && frame > 1e-4 { exposure / frame } else { 0.0 }
}

pub struct CameraMotionBlurPlugin;

impl Plugin for CameraMotionBlurPlugin {
    fn build(&self, app: &mut App) {
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        load_internal_asset!(app, SHADER, "motion_blur.wgsl", |source, path| {
            crate::shader_safety::from_wgsl(shader::source(source, false), path)
        });
        load_internal_asset!(app, MSAA_SHADER, "motion_blur.wgsl", |source, path| {
            crate::shader_safety::from_wgsl(shader::source(source, true), path)
        });
        crate::pipeline_warmup::register::<pipeline::BlurPipeline>(app);
        app.sub_app_mut(RenderApp)
            .init_resource::<HandViewShift>()
            .add_systems(ExtractSchedule, extract_settings)
            .add_systems(RenderStartup, pipeline::init)
            .add_systems(
                Render,
                (
                    graph::sync_graph.in_set(RenderSystems::Prepare),
                    prepare::prepare_views
                        .in_set(RenderSystems::PrepareBindGroups)
                        .after(crate::actor_render::prepare_actor_bind_group),
                ),
            );
    }
}

/// All transparent passes use the same readiness decision, including stationary and reset frames.
pub(crate) fn applies(world: &World, entity: Entity) -> bool {
    use bevy::render::{
        render_resource::PipelineCache,
        view::{ViewDepthStencilTexture, ViewTarget},
    };
    let (Some(state), Some(target), Some(depth), Some(cache)) = (
        world.get::<prepare::BlurView>(entity),
        world.get::<ViewTarget>(entity),
        world.get::<ViewDepthStencilTexture>(entity),
        world.get_resource::<PipelineCache>(),
    ) else {
        return false;
    };
    state.active
        && cache.get_render_pipeline(state.pipeline).is_some()
        && [
            state.row_pipeline,
            state.footprint_pipeline,
            state.resolve_pipeline,
        ]
        .into_iter()
        .all(|id| cache.get_render_pipeline(id).is_some())
        && state
            .binding(
                target.main_texture_view().id(),
                crate::scene_sampling::view_depth(depth).id(),
            )
            .is_some()
}

type MainCameras<'w, 's> =
    Query<'w, 's, (RenderEntity, Option<&'static CameraMotionBlur>), With<Camera3d>>;

/// Camera entities are already synchronized; setting changes retain their scene and depth targets.
fn extract_settings(
    mut commands: Commands,
    cameras: Extract<MainCameras>,
    mut settings: Query<&mut CameraMotionBlur>,
) {
    for (entity, desired) in &cameras {
        match (settings.get_mut(entity), desired) {
            (Ok(mut current), Some(desired)) => {
                if *current != *desired {
                    *current = *desired;
                }
            }
            (Ok(_), None) => {
                commands.entity(entity).remove::<CameraMotionBlur>();
            }
            (Err(_), Some(desired)) => {
                commands.entity(entity).insert(*desired);
            }
            (Err(_), None) => {}
        }
    }
}
