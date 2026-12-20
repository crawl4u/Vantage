//! Blurs motion the way a video shot at a high frame rate and averaged down to a lower one does: each picture is the
//! average of what was on screen over a short exposure, with nothing before it fading in slowly.
//!
//! The average is a chain of [`STAGES`] equal one-pole filters, which together make a short, even window with the
//! same length and centre as a box of the exposure's width but no long tail. Each stage is a full-precision texture
//! updated in place by the blend unit; it runs on the resolved scene, hand and held item included, before nametags,
//! mod overlays and the HUD.

use bevy::{
    asset::{load_internal_asset, uuid_handle},
    core_pipeline::Core3dSystems,
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        Extract, ExtractSchedule, sync_world::RenderEntity,
        render_resource::*,
        renderer::{RenderContext, RenderDevice},
        view::ViewTarget,
    },
};
use render_scene::FrameBlend;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

pub(crate) const SHADER: Handle<Shader> = uuid_handle!("4b0c5a52-3f0e-4d7e-9d52-1d6f3e0b7a21");

/// Filters in the chain; three or four make the window even enough to look like averaged frames.
const STAGES: usize = 4;
/// Full-precision stages, so small per-frame steps are not rounded away.
const HISTORY_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// Installs the blend pass; views pay for it only while they carry [`FrameBlend`].
pub struct FrameBlendPlugin;

impl Plugin for FrameBlendPlugin {
    fn build(&self, app: &mut App) {
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        load_internal_asset!(app, SHADER, "frame_blend.wgsl", |source: &str, path: std::borrow::Cow<str>| {
            crate::shader_safety::from_wgsl(source.to_owned(), path.into_owned())
        });
        app.sub_app_mut(RenderApp)
            .add_systems(ExtractSchedule, extract_settings)
            .add_systems(RenderStartup, init)
            .add_systems(Render, prepare_views.in_set(RenderSystems::PrepareBindGroups))
            .add_systems(
                bevy::core_pipeline::Core3d,
                crate::gpu_timing::profiled(frame_blend, None, "FrameBlendLabel")
                    .in_set(Core3dSystems::EarlyPostProcess),
            );
    }
}

type MainCameras<'w, 's> = Query<'w, 's, (RenderEntity, Option<&'static FrameBlend>), With<Camera3d>>;

/// Copies each camera's request to its render-world twin and drops it when the request ends.
fn extract_settings(mut commands: Commands, cameras: Extract<MainCameras>, mut current: Query<&mut FrameBlend>) {
    for (entity, desired) in &cameras {
        match (current.get_mut(entity), desired) {
            (Ok(mut current), Some(desired)) => {
                if *current != *desired {
                    *current = *desired;
                }
            }
            (Ok(_), None) => {
                commands.entity(entity).remove::<FrameBlend>();
            }
            (Err(_), Some(desired)) => {
                commands.entity(entity).insert(*desired);
            }
            (Err(_), None) => {}
        }
    }
}

#[derive(Resource)]
struct BlendPipeline {
    layout: BindGroupLayoutDescriptor,
    /// The stage filter, drawing into [`HISTORY_FORMAT`] with the blend constant as the share that stays.
    stage: Option<CachedRenderPipelineId>,
    /// The final copy of the last stage onto the scene, in the scene's format.
    present: std::collections::HashMap<TextureFormat, CachedRenderPipelineId>,
}

impl BlendPipeline {
    fn queue(&self, cache: &PipelineCache, format: TextureFormat, blend: Option<BlendState>) -> CachedRenderPipelineId {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("frame blend".into()),
            layout: vec![self.layout.clone()],
            vertex: VertexState { shader: SHADER, entry_point: Some("vertex".into()), ..default() },
            fragment: Some(FragmentState {
                shader: SHADER,
                entry_point: Some("fragment".into()),
                targets: vec![Some(ColorTargetState { format, blend, write_mask: ColorWrites::ALL })],
                ..default()
            }),
            ..default()
        })
    }

    fn pipelines(&mut self, cache: &PipelineCache, format: TextureFormat) -> (CachedRenderPipelineId, CachedRenderPipelineId) {
        // new = source * (1 - c) + stage * c: the stage keeps the constant's share of what it held.
        let keep = BlendComponent {
            src_factor: BlendFactor::OneMinusConstant,
            dst_factor: BlendFactor::Constant,
            operation: BlendOperation::Add,
        };
        let stage = match self.stage {
            Some(id) => id,
            None => {
                let id = self.queue(cache, HISTORY_FORMAT, Some(BlendState { color: keep, alpha: keep }));
                self.stage = Some(id);
                id
            }
        };
        let present = match self.present.get(&format) {
            Some(id) => *id,
            None => {
                let id = self.queue(cache, format, None);
                self.present.insert(format, id);
                id
            }
        };
        (stage, present)
    }
}

fn init(mut commands: Commands) {
    commands.insert_resource(BlendPipeline {
        layout: BindGroupLayoutDescriptor::new(
            "frame blend",
            &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: false },
                    view_dimension: TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        ),
        stage: None,
        present: Default::default(),
    });
}

/// One view's chain of filter stages.
#[derive(Component)]
struct BlendView {
    stages: [Texture; STAGES],
    views: [TextureView; STAGES],
    stage_pipeline: CachedRenderPipelineId,
    present_pipeline: CachedRenderPipelineId,
    /// The share each stage keeps of what it held, as `f32` bits; zero overwrites the stages with the scene.
    keep: AtomicU32,
    /// Whether the stages hold a picture yet.
    primed: AtomicBool,
    epoch: AtomicU64,
    format: TextureFormat,
}

/// The share a one-pole filter keeps after `delta_seconds`, for a time constant that makes [`STAGES`] of them as long
/// as `exposure_seconds` of averaging: the window's centre sits half an exposure back.
fn keep_share(exposure_seconds: f32, delta_seconds: f32) -> f32 {
    if exposure_seconds <= 1e-6 || delta_seconds <= 0.0 {
        return 0.0;
    }
    let constant = exposure_seconds / (2.0 * STAGES as f32);
    (-delta_seconds / constant).exp().clamp(0.0, 0.999)
}

fn prepare_views(
    mut commands: Commands,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
    mut pipeline: ResMut<BlendPipeline>,
    views: Query<(Entity, &FrameBlend, &ViewTarget, Option<&BlendView>)>,
    stale: Query<Entity, (With<BlendView>, Without<FrameBlend>)>,
) {
    for entity in &stale {
        commands.entity(entity).remove::<BlendView>();
    }
    for (entity, settings, target, view) in &views {
        let size = target.main_texture().size();
        let format = target.main_texture_format();
        let (stage_pipeline, present_pipeline) = pipeline.pipelines(&cache, format);
        let keep = keep_share(settings.exposure_seconds, settings.delta_seconds);
        if let Some(view) = view
            && view.stages[0].size() == size
            && view.format == format
        {
            if view.epoch.swap(settings.reset_epoch, Ordering::Relaxed) != settings.reset_epoch {
                view.primed.store(false, Ordering::Relaxed);
            }
            // With no picture held yet the stages are overwritten by the scene as it is.
            let keep = if view.primed.load(Ordering::Relaxed) { keep } else { 0.0 };
            view.keep.store(keep.to_bits(), Ordering::Relaxed);
            continue;
        }
        let bytes = u64::from(size.width) * u64::from(size.height) * u64::from(HISTORY_FORMAT.block_copy_size(None).unwrap_or(8)) * STAGES as u64;
        let stages = crate::gpu_allocation::checked(&device, "frame blend history", bytes, || {
            std::array::from_fn::<_, STAGES, _>(|_| {
                device.create_texture(&TextureDescriptor {
                    label: Some("frame blend history"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format: HISTORY_FORMAT,
                    usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
            })
        });
        let Some(stages) = stages else {
            commands.entity(entity).remove::<BlendView>();
            continue;
        };
        let views = stages.each_ref().map(|texture| texture.create_view(&TextureViewDescriptor::default()));
        commands.entity(entity).insert(BlendView {
            stages,
            views,
            stage_pipeline,
            present_pipeline,
            keep: AtomicU32::new(0),
            primed: AtomicBool::new(false),
            epoch: AtomicU64::new(settings.reset_epoch),
            format,
        });
    }
}

type BlendQuery = (&'static ViewTarget, &'static BlendView);

fn frame_blend(
    world: &World,
    query: bevy::render::renderer::ViewQuery<BlendQuery>,
    mut context: RenderContext,
) -> bevy::ecs::error::Result {
    let entity = query.entity();
    let (target, view) = query.into_inner();
    let context = &mut context;
    if crate::scene_target::unavailable(world, entity) {
        return Ok(());
    }
    let cache = world.resource::<PipelineCache>();
    let (Some(stage), Some(present)) = (
        cache.get_render_pipeline(view.stage_pipeline),
        cache.get_render_pipeline(view.present_pipeline),
    ) else {
        return Ok(());
    };
    crate::scene_target::ensure_resolved(world, entity, context);
    let layout = cache.get_bind_group_layout(&world.resource::<BlendPipeline>().layout);
    let keep = f32::from_bits(view.keep.load(Ordering::Relaxed));
    let device = context.render_device().clone();
    let bind = |source: &TextureView| {
        device.create_bind_group(
            "frame blend",
            &layout,
            &[BindGroupEntry { binding: 0, resource: BindingResource::TextureView(source) }],
        )
    };
    // Each stage reads the one before it (the first reads the scene) and is filtered in place.
    let mut source = target.main_texture_view().clone();
    for (index, stage_view) in view.views.iter().enumerate() {
        let group = bind(&source);
        let attachments = [Some(RenderPassColorAttachment {
            view: stage_view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
        })];
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("frame blend stage"),
            color_attachments: &attachments,
            depth_stencil_attachment: None,
            timestamp_writes: (index == 0)
                .then(|| crate::gpu_timing::render_pass_timestamps(world, render_scene::RuntimeStage::GpuPost))
                .flatten(),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_render_pipeline(stage);
        pass.set_blend_constant(LinearRgba::new(keep, keep, keep, keep));
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        source = stage_view.clone();
    }
    let group = bind(&source);
    let attachments = [Some(RenderPassColorAttachment {
        view: target.main_texture_view(),
        depth_slice: None,
        resolve_target: None,
        ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
    })];
    let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("frame blend present"),
        color_attachments: &attachments,
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_render_pipeline(present);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
    drop(pass);
    view.primed.store(true, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filter_fades_at_the_same_speed_at_any_frame_rate() {
        let exposure = 1.0 / 120.0;
        let over_a_second = |fps: f32| (0..fps as u32).fold(1.0_f32, |left, _| left * keep_share(exposure, 1.0 / fps));
        assert!((over_a_second(500.0) - over_a_second(2000.0)).abs() < 1e-3, "a second of frames leaves the same share");
    }

    #[test]
    fn no_exposure_or_no_time_overwrites_the_stages_with_the_scene() {
        assert_eq!(keep_share(0.0, 0.01), 0.0);
        assert_eq!(keep_share(0.01, 0.0), 0.0);
        let longer = keep_share(0.02, 0.001);
        assert!(longer > keep_share(0.005, 0.001) && longer < 1.0, "a longer exposure holds on to more");
    }
}
