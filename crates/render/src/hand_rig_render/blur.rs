//! Motion blur for the first-person rig: the held item and arm are drawn several times across the exposure, each time
//! posed a little earlier, and the copies are averaged into a layer that goes over the scene. That is the same average
//! a high-frame-rate recording gives, so the item, its glint and the arm blur along their own animation.

use super::*;
use bevy::render::render_resource::{
    BindingResource, BlendComponent, BlendFactor, BlendOperation, BufferDescriptor, MultisampleState,
};

/// Poses drawn across one exposure. Few enough that each stays a crisp image, as in a recording averaged from a few
/// sharp frames, instead of melting into a soft gradient.
pub(super) const SUBFRAMES: usize = 8;
/// The spacing of the per-draw offsets in [`HandBlurGpu::uniform`], the largest uniform offset alignment.
const SLOT: u64 = 256;
/// How much longer than the exposure the poses span.
/// How much of the camera's turn the hand shows. It is held fixed to the camera, so it smears less than the world.
const TURN_SHARE: f32 = 0.35;
/// The most frames the copies span, so one stall never smears the hand across a long run of poses.
const MAX_FRAMES: f32 = 1.0;
/// The smallest on-screen shift over the exposure, in normalised device units, that is blurred.
const DEAD_ZONE: f32 = 0.004;
/// The longest the whole trail may reach across the screen, in normalised device units.
const MAX_SHIFT: f32 = 0.2;
/// The layer keeps coverage next to premultiplied colour.
const LAYER_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// The offscreen layer the copies are added into, with a depth buffer of its own.
pub(super) struct Layer {
    _texture: Texture,
    pub(super) view: TextureView,
    _scratch: Texture,
    /// One copy of the rig, drawn with ordinary blending before it is added to the average.
    pub(super) scratch_view: TextureView,
    pub(super) scratch_group: BindGroup,
    _depth: Texture,
    pub(super) depth_view: TextureView,
    size: [u32; 2],
    /// Binds the layer for the composite over the scene.
    pub(super) composite_group: BindGroup,
}

pub(super) struct HandBlurGpu {
    pub(super) layer: Option<Layer>,
    pub(super) subframe_layout: BindGroupLayoutDescriptor,
    composite_layout: BindGroupLayoutDescriptor,
    pub(super) uniform: Buffer,
    pub(super) subframe_group: Option<BindGroup>,
    accumulate: [Option<CachedRenderPipelineId>; 4],
    add: Option<CachedRenderPipelineId>,
    composite: std::collections::HashMap<(TextureFormat, bool), CachedRenderPipelineId>,
    /// The pipelines the frame's blur uses, once both are queued; `None` means no blur this frame.
    pub(super) pipelines: Option<(CachedRenderPipelineId, CachedRenderPipelineId, CachedRenderPipelineId)>,
    written: Option<(f32, bevy::math::Vec2)>,
    /// Where the rig's bones last sat on screen, to measure how far the pose itself moved between frames.
    /// The rig as posed last frame, the other end of the copies' span.
    pub(super) last_pose: Vec<[[f32; 4]; 3]>,
    pub(super) last_geometry: Option<u64>,
    /// This frame's and last frame's posed bones, as the two bone streams (one when the layout is compact).
    pub(super) bones: [Option<Buffer>; 2],
    /// The rig bound over those bones; `None` until they exist.
    pub(super) group: Option<BindGroup>,
    /// Where each instance sat last frame, and the buffer the shader reads it from.
    pub(super) last_rows: Vec<[[f32; 4]; 3]>,
    pub(super) last_rows_buffer: Option<Buffer>,
}

impl HandBlurGpu {
    pub(super) fn new(device: &RenderDevice) -> Self {
        let subframe_layout = BindGroupLayoutDescriptor::new(
            "first-person rig subframe",
            &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: BufferSize::new(16),
                },
                count: None,
            },
            BindGroupLayoutEntry {
                binding: 1,
                visibility: ShaderStages::VERTEX,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        );
        let composite_layout = BindGroupLayoutDescriptor::new(
            "first-person rig blur layer",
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
        );
        let uniform = device.create_buffer(&BufferDescriptor {
            label: Some("first-person rig subframe offsets"),
            size: SLOT * SUBFRAMES as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            layer: None,
            subframe_layout,
            composite_layout,
            uniform,
            subframe_group: None,
            accumulate: [None; 4],
            add: None,
            composite: Default::default(),
            pipelines: None,
            written: None,
            last_pose: Vec::new(),
            last_geometry: None,
            bones: [None, None],
            group: None,
            last_rows: Vec::new(),
            last_rows_buffer: None,
        }
    }

    /// The offset of draw `index` in the offsets buffer, for the dynamic bind.
    pub(super) fn offset(index: usize) -> u32 {
        (index as u64 * SLOT) as u32
    }

    /// Readies the layer, pipelines and offsets for an exposure of `exposure_seconds`; with none, the rig draws plainly.
    #[expect(clippy::too_many_arguments, reason = "the render resources the blur needs are separate parameters")]
    pub(super) fn prepare(
        &mut self,
        device: &RenderDevice,
        uploads: &crate::upload_staging::FrameUploads<'_>,
        cache: &PipelineCache,
        rig_layout: &BindGroupLayoutDescriptor,
        size: [u32; 2],
        samples: u32,
        hdr: bool,
        encoded: bool,
        exposure_seconds: f32,
        view_shift: bevy::math::Vec2,
        frame_seconds: f32,
    ) {
        self.pipelines = None;
        if exposure_seconds <= 1e-5 {
            return;
        }
        if self.layer.as_ref().is_none_or(|layer| layer.size != size) {
            self.layer = self.make_layer(device, cache, size);
        }
        if self.layer.is_none() {
            return;
        }
        let variant = usize::from(hdr) + usize::from(encoded) * 2;
        let accumulate = *self.accumulate[variant].get_or_insert_with(|| {
            let mut descriptor = specialized_pipeline(rig_layout.clone(), 1, hdr, encoded);
            descriptor.layout.push(self.subframe_layout.clone());
            descriptor.vertex.shader_defs.push("ACCUMULATE".into());
            let fragment = descriptor.fragment.as_mut().expect("rig fragment");
            fragment.shader_defs.push("ACCUMULATE".into());
            // Premultiplied "over", so translucent parts of one copy blend as they do in the plain draw.
            let over = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::OneMinusSrcAlpha, operation: BlendOperation::Add };
            let target = fragment.targets[0].as_mut().expect("rig target");
            target.format = LAYER_FORMAT;
            target.blend = Some(BlendState { color: over, alpha: over });
            cache.queue_render_pipeline(descriptor)
        });
        let scene_format = if hdr { render_scene::SCENE_HDR_FORMAT } else { render_scene::SCENE_COLOR_FORMAT };
        let scene_format = if encoded { scene_format.remove_srgb_suffix() } else { scene_format };
        let composite = *self.composite.entry((scene_format, samples > 1)).or_insert_with(|| {
            let over = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::OneMinusSrcAlpha, operation: BlendOperation::Add };
            cache.queue_render_pipeline(RenderPipelineDescriptor {
                label: Some("first-person rig blur layer".into()),
                layout: vec![self.composite_layout.clone()],
                vertex: VertexState { shader: crate::frame_blend::SHADER, entry_point: Some("vertex".into()), ..default() },
                fragment: Some(FragmentState {
                    shader: crate::frame_blend::SHADER,
                    entry_point: Some("layer".into()),
                    targets: vec![Some(ColorTargetState {
                        format: scene_format,
                        blend: Some(BlendState { color: over, alpha: over }),
                        write_mask: ColorWrites::ALL,
                    })],
                    ..default()
                }),
                multisample: MultisampleState { count: samples, ..default() },
                ..default()
            })
        });
        // How many rendered frames the exposure spans; the copies pose the rig that far back across it.
        let frames = if frame_seconds > 1e-4 { (exposure_seconds / frame_seconds).min(MAX_FRAMES) } else { 0.0 };
        // A small camera drift is no motion worth blurring; only what exceeds it counts.
        let view_shift = view_shift * TURN_SHARE;
        let length = view_shift.length();
        let view_shift = if length > DEAD_ZONE { view_shift * ((length - DEAD_ZONE) / length) } else { bevy::math::Vec2::ZERO }
            .clamp_length_max(MAX_SHIFT);
        if self.written != Some((frames, view_shift)) {
            // Copy k is posed `frames` * k / (SUBFRAMES - 1) back from now, and slid back along the camera's turn by
            // the same share: the first is the current frame and the last the oldest. Equal weights average them.
            let mut bytes = vec![0u8; SLOT as usize * SUBFRAMES];
            for index in 0..SUBFRAMES {
                let share = index as f32 / (SUBFRAMES - 1) as f32;
                let at = index * SLOT as usize;
                let values = [frames * share, 0.0, view_shift.x * share, view_shift.y * share];
                for (slot, value) in values.iter().enumerate() {
                    bytes[at + slot * 4..at + slot * 4 + 4].copy_from_slice(&value.to_le_bytes());
                }
            }
            uploads.write(&self.uniform, 0, &bytes);
            self.written = Some((frames, view_shift));
        }
        let add = *self.add.get_or_insert_with(|| {
            // new = copy * constant + average: the pass's blend constant is the copy's share.
            let add = BlendComponent { src_factor: BlendFactor::Constant, dst_factor: BlendFactor::One, operation: BlendOperation::Add };
            cache.queue_render_pipeline(RenderPipelineDescriptor {
                label: Some("first-person rig blur average".into()),
                layout: vec![self.composite_layout.clone()],
                vertex: VertexState { shader: crate::frame_blend::SHADER, entry_point: Some("vertex".into()), ..default() },
                fragment: Some(FragmentState {
                    shader: crate::frame_blend::SHADER,
                    entry_point: Some("fragment".into()),
                    targets: vec![Some(ColorTargetState {
                        format: LAYER_FORMAT,
                        blend: Some(BlendState { color: add, alpha: add }),
                        write_mask: ColorWrites::ALL,
                    })],
                    ..default()
                }),
                ..default()
            })
        });
        self.pipelines = Some((accumulate, add, composite));
    }

    fn make_layer(&self, device: &RenderDevice, cache: &PipelineCache, size: [u32; 2]) -> Option<Layer> {
        let extent = Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
        let texels = u64::from(size[0]) * u64::from(size[1]);
        let (texture, scratch, depth) = crate::gpu_allocation::checked(device, "first-person rig blur layer", texels * 20, || {
            let make = |label, format, usage| {
                device.create_texture(&TextureDescriptor {
                    label: Some(label),
                    size: extent,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
            };
            (
                make("first-person rig blur layer", LAYER_FORMAT, TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING),
                make("first-person rig blur copy", LAYER_FORMAT, TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING),
                make("first-person rig blur depth", CORE_3D_DEPTH_FORMAT, TextureUsages::RENDER_ATTACHMENT),
            )
        })?;
        let view = texture.create_view(&TextureViewDescriptor::default());
        let depth_view = depth.create_view(&TextureViewDescriptor::default());
        let composite_group = device.create_bind_group(
            "first-person rig blur layer",
            &cache.get_bind_group_layout(&self.composite_layout),
            &[BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&view) }],
        );
        let scratch_view = scratch.create_view(&TextureViewDescriptor::default());
        let scratch_group = device.create_bind_group(
            "first-person rig blur copy",
            &cache.get_bind_group_layout(&self.composite_layout),
            &[BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&scratch_view) }],
        );
        Some(Layer { _texture: texture, view, _scratch: scratch, scratch_view, scratch_group, _depth: depth, depth_view, size, composite_group })
    }
}
