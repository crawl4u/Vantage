//! Native Vantage's world drawing: its geometry and instances live in a retained store of its
//! own, its entity highlights in a mask store, and the committed result is handed to the scene
//! renderer beside every other drawing source.

use bevy::prelude::Resource;
use mod_api::drawing::{DrawingHandle, DrawingPermissions, DrawingSession, MaskDepth, MaskStyle};
use mod_render::{
    RenderOutput,
    masks::{MaskError, MaskStore},
    retained::{self as domain, Store},
};
use std::sync::Arc;
use vantage::host::{drawing as wit, masks as wit_masks, render as render_wit};

/// The committed drawing, shared with the scene publisher.
#[derive(Clone, Default, Resource)]
pub(crate) struct NativeRenderOutput {
    pub(crate) output: RenderOutput,
    pub(crate) generation: u64,
}

/// The pass whose strength sets the game's own motion blur instead of drawing anything.
const MOTION_BLUR_PASS: &str = "vantage_blur";

/// Retained geometry, instances and masks owned by native Vantage.
pub(super) struct NativeDrawing {
    store: Store,
    masks: MaskStore,
    session: DrawingSession,
    output: RenderOutput,
    generation: u64,
    changed: bool,
    /// Calls this frame: geometry, create, update, group, remove.
    calls: [u32; 5],
    errors_logged: u32,
    /// The post passes Vantage registered, which stay until it removes them.
    passes: Vec<mod_render::Pass>,
}

impl Default for NativeDrawing {
    fn default() -> Self {
        Self {
            store: Store::default(),
            masks: MaskStore::default(),
            session: DrawingSession::default(),
            output: RenderOutput::default(),
            generation: 0,
            changed: false,
            calls: [0; 5],
            errors_logged: 0,
            passes: Vec::new(),
        }
    }
}

impl NativeDrawing {
    /// What this connection and dimension permit; nothing outside a world.
    pub(super) fn permissions(&self) -> DrawingPermissions {
        self.session.permissions
    }

    /// Follows the connected world; leaving it releases every handle and drawing.
    pub(super) fn bind(&mut self, session: DrawingSession) {
        if self.session == session {
            return;
        }
        self.session = session;
        self.store.revoke();
        self.store.bind_session(session.connection, session.dimension);
        self.masks.revoke();
        self.masks.bind(session);
        self.output = RenderOutput::default();
        self.generation = mod_render::next_owner();
        self.changed = true;
    }

    /// Supplies the nearby actors drawings may anchor to, and retires those that left.
    pub(super) fn reconcile_entities(
        &mut self,
        candidates: Vec<domain::EntityKey>,
        gone: impl Fn(&domain::EntityKey) -> bool,
    ) {
        let removed: Vec<_> = self
            .store
            .entity_keys()
            .into_iter()
            .filter(|key| gone(key))
            .collect();
        let candidates = if self.session.permissions.entity_observe {
            candidates
        } else {
            Vec::new()
        };
        let _ = self.store.reconcile_entities(candidates, &removed);
    }

    /// Supplies the actors masks may select, with their render cost.
    pub(super) fn publish_mask_targets(&mut self, targets: &[(mod_api::drawing::MaskEntity, u64)]) {
        self.masks.publish_targets(targets);
    }

    /// Starts one frame's calls.
    pub(super) fn begin(&mut self) {
        self.calls = [0; 5];
        self.store.begin();
        self.masks.begin();
    }

    /// Registers or replaces a post pass: the shader is checked and composed here, and an unchanged one is left alone.
    pub(super) fn register_pass(&mut self, spec: &render_wit::PassSpec) -> Result<(), String> {
        if !mod_render::pass_name_valid(&spec.name) {
            return Err("invalid pass name".into());
        }
        let existing = self.passes.iter().position(|pass| pass.name == spec.name);
        if let Some(at) = existing
            && *self.passes[at].source == *spec.source
            && self.passes[at].depth == spec.depth
        {
            if self.passes[at].order != spec.order {
                self.passes[at].order = spec.order;
                self.changed = true;
            }
            return Ok(());
        }
        if existing.is_none() && self.passes.len() >= mod_api::MAX_RENDER_PASSES {
            return Err("render pass budget exhausted".into());
        }
        let shader = mod_render::shader::compose_masked(&spec.source, spec.depth, 0)?;
        let mut pass = mod_render::Pass {
            name: spec.name.clone(),
            order: spec.order,
            depth: spec.depth,
            masks: Vec::new(),
            source: spec.source.as_str().into(),
            shader: shader.into(),
            revision: mod_render::next_owner(),
            enabled: true,
            params: [0.0; mod_api::MAX_PASS_PARAMS],
        };
        match existing {
            Some(at) => {
                pass.enabled = self.passes[at].enabled;
                pass.params = self.passes[at].params;
                self.passes[at] = pass;
            }
            None => self.passes.push(pass),
        }
        self.changed = true;
        Ok(())
    }

    /// Switches a registered pass on or off and sets its parameters.
    pub(super) fn update_pass(&mut self, name: &str, enabled: bool, params: &[f32]) -> Result<(), String> {
        if params.len() > mod_api::MAX_PASS_PARAMS || !params.iter().all(|value| value.is_finite()) {
            return Err("pass params must be at most 16 finite values".into());
        }
        let mut values = [0.0; mod_api::MAX_PASS_PARAMS];
        values[..params.len()].copy_from_slice(params);
        let pass = self.passes.iter_mut().find(|pass| pass.name == name).ok_or_else(|| "unknown render pass".to_owned())?;
        if pass.enabled != enabled || pass.params != values {
            pass.enabled = enabled;
            pass.params = values;
            self.changed = true;
        }
        Ok(())
    }

    /// The shutter angle the motion blur pass asks for, in degrees, while it is on. The game's own blur draws it.
    pub(super) fn motion_blur_degrees(&self) -> Option<f32> {
        self.passes.iter().find(|pass| pass.name == MOTION_BLUR_PASS && pass.enabled).map(|pass| pass.params[0] * 360.0)
    }

    /// Removes a registered pass.
    pub(super) fn remove_pass(&mut self, name: &str) -> Result<(), String> {
        let before = self.passes.len();
        self.passes.retain(|pass| pass.name != name);
        if self.passes.len() == before {
            return Err("unknown render pass".into());
        }
        self.changed = true;
        Ok(())
    }

    /// Publishes what the frame drew, bumping the generation only when something changed.
    pub(super) fn finish(&mut self) -> Option<NativeRenderOutput> {
        self.store.commit();
        let masks = self.masks.commit();
        let retained = if self.store.snapshot().instances.is_empty() {
            Vec::new()
        } else {
            vec![Arc::clone(self.store.snapshot())]
        };
        let same = retained.len() == self.output.retained.len()
            && retained
                .iter()
                .zip(&self.output.retained)
                .all(|(a, b)| Arc::ptr_eq(a, b))
            && Arc::ptr_eq(&masks, &self.output.masks);
        if same && !self.changed {
            return None;
        }
        self.changed = false;
        self.output.passes = self.passes.iter().filter(|pass| pass.enabled && pass.name != MOTION_BLUR_PASS).cloned().collect();
        self.output.passes.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.name.cmp(&b.name)));
        self.output.retained = retained;
        self.output.masks = masks;
        self.generation = mod_render::next_owner();
        Some(NativeRenderOutput {
            output: self.output.clone(),
            generation: self.generation,
        })
    }

    /// Counts one call and logs the first few refusals, which would otherwise be silent.
    fn note<T>(&mut self, which: usize, what: &str, result: Result<T, wit::DrawError>) -> Result<T, wit::DrawError> {
        self.calls[which] += 1;
        if let Err(error) = &result
            && self.errors_logged < 16
        {
            self.errors_logged += 1;
            bevy::log::info!("VANTAGE_DRAW {what} refused: {:?} {}", error.code as u8, error.detail);
        }
        result
    }

    fn allowed(&self) -> Result<DrawingPermissions, wit::DrawError> {
        let permissions = self.session.permissions;
        if permissions.world_draw {
            Ok(permissions)
        } else {
            Err(error(domain::DrawError {
                code: domain::ErrorCode::Denied,
                detail: "world drawing",
            }))
        }
    }
}

fn handle(handle: wit::Handle) -> DrawingHandle {
    DrawingHandle {
        owner: handle.owner,
        generation: handle.generation,
        slot: handle.slot,
    }
}

fn token(handle: DrawingHandle) -> wit::Handle {
    wit::Handle {
        owner: handle.owner,
        generation: handle.generation,
        slot: handle.slot,
    }
}

fn error(error: domain::DrawError) -> wit::DrawError {
    wit::DrawError {
        detail: error.detail.into(),
        code: match error.code {
            domain::ErrorCode::Denied => wit::ErrorCode::Denied,
            domain::ErrorCode::Invalid => wit::ErrorCode::Invalid,
            domain::ErrorCode::BudgetExceeded => wit::ErrorCode::BudgetExceeded,
            domain::ErrorCode::StaleHandle => wit::ErrorCode::StaleHandle,
            domain::ErrorCode::Unsupported => wit::ErrorCode::Unsupported,
            domain::ErrorCode::InUse => wit::ErrorCode::InUse,
        },
    }
}

fn mask_error(value: MaskError) -> wit::DrawError {
    let (code, detail) = match value {
        MaskError::Invalid => (wit::ErrorCode::Invalid, "invalid mask appearance"),
        MaskError::Denied => (wit::ErrorCode::Denied, "entity mask authority denied"),
        MaskError::StaleHandle => (wit::ErrorCode::StaleHandle, "unknown owner or actor incarnation"),
        MaskError::BudgetExceeded => (wit::ErrorCode::BudgetExceeded, "entity mask selection budget exceeded"),
    };
    wit::DrawError { code, detail: detail.into() }
}

fn vertex(v: &wit::Vertex) -> domain::Vertex {
    domain::Vertex {
        position: v.position.into(),
        color: v.color.into(),
        uv: v.uv.into(),
        data: v.data.into(),
    }
}

fn instance(spec: &wit::Instance) -> domain::Instance {
    domain::Instance {
        geometry: handle(spec.geometry),
        material: spec.material.map(handle),
        clip: spec.clip.map(handle),
        params: std::array::from_fn(|index| spec.params.get(index).copied().unwrap_or(0.)),
        anchor: match &spec.anchor {
            wit::Anchor::World(anchor) => domain::Anchor::World {
                dimension: anchor.dimension,
                origin: anchor.origin.into(),
            },
            wit::Anchor::Block(anchor) => domain::Anchor::Block {
                dimension: anchor.dimension,
                position: anchor.position.into(),
            },
            wit::Anchor::Camera => domain::Anchor::Camera,
            wit::Anchor::Entity(anchor) => domain::Anchor::Entity(domain::EntityAnchor {
                entity: handle(anchor.entity),
                body_rotation: anchor.body_rotation,
            }),
        },
        transform: domain::Transform {
            translation: spec.transform.translation.into(),
            rotation: spec.transform.rotation.into(),
            scale: spec.transform.scale.into(),
        },
        tint: spec.tint.into(),
        depth: match spec.depth {
            wit::Depth::Test => domain::Depth::Test,
            wit::Depth::Always => domain::Depth::Always,
        },
        blend: match spec.blend {
            wit::Blend::Premultiplied => domain::Blend::Premultiplied,
            wit::Blend::Additive => domain::Blend::Additive,
        },
        width: spec.width,
        width_mode: match spec.width_mode {
            wit::WidthMode::World => domain::WidthMode::World,
            wit::WidthMode::Pixels => domain::WidthMode::Pixels,
        },
        join: match spec.join {
            wit::Join::Bevel => domain::Join::Bevel,
            wit::Join::Miter => domain::Join::Miter,
            wit::Join::Round => domain::Join::Round,
        },
        cap: match spec.cap {
            wit::Cap::Butt => domain::Cap::Butt,
            wit::Cap::Round => domain::Cap::Round,
        },
    }
}

impl wit::Api for NativeDrawing {
    fn capabilities(&mut self) -> wit::Permissions {
        let p = self.session.permissions;
        let mut result = wit::Permissions::empty();
        for (enabled, permission) in [
            (p.world_draw, wit::Permissions::WORLD_DRAW),
            (p.entity_observe, wit::Permissions::ENTITY_OBSERVE),
            (p.entity_highlight, wit::Permissions::ENTITY_HIGHLIGHT),
            (p.render_through_walls, wit::Permissions::RENDER_THROUGH_WALLS),
            (p.render_material, wit::Permissions::RENDER_MATERIAL),
            (p.render_post, wit::Permissions::RENDER_POST),
        ] {
            if enabled {
                result |= permission;
            }
        }
        result
    }

    fn create_geometry(&mut self, spec: &wit::GeometrySpec) -> Result<wit::Handle, wit::DrawError> {
        self.allowed()?;
        let spec = match spec {
            wit::GeometrySpec::Triangles(mesh) => domain::GeometrySpec::Triangles {
                vertices: mesh.vertices.iter().map(vertex).collect(),
                indices: mesh.indices.clone(),
            },
            wit::GeometrySpec::Line(line) => domain::GeometrySpec::Polyline {
                vertices: line.vertices.iter().map(vertex).collect(),
                closed: line.closed,
            },
            wit::GeometrySpec::Blocks(_) => {
                return Err(error(domain::DrawError {
                    code: domain::ErrorCode::Unsupported,
                    detail: "block geometry",
                }));
            }
        };
        self.changed = true;
        let result = self.store.create_geometry(spec).map(token).map_err(error);
        self.note(0, "create_geometry", result)
    }

    fn create(&mut self, spec: &wit::Instance) -> Result<wit::Handle, wit::DrawError> {
        let permissions = self.allowed()?;
        self.changed = true;
        let result = self.store.create(instance(spec), permissions).map(token).map_err(error);
        self.note(1, "create", result)
    }

    fn update(&mut self, id: wit::Handle, spec: &wit::Instance) -> Result<(), wit::DrawError> {
        let permissions = self.allowed()?;
        self.changed = true;
        let result = self.store.update(handle(id), instance(spec), permissions).map_err(error);
        self.note(2, "update", result)
    }

    fn replace_frame_group(&mut self, name: &str, draws: &[wit::Instance]) -> Result<(), wit::DrawError> {
        let permissions = self.allowed()?;
        self.changed = true;
        let result = self
            .store
            .replace_group(name.to_owned(), draws.iter().map(instance).collect(), permissions)
            .map_err(error);
        self.note(3, "replace_frame_group", result)
    }

    fn remove(&mut self, id: wit::Handle) -> Result<(), wit::DrawError> {
        self.allowed()?;
        self.changed = true;
        let result = self.store.remove(handle(id)).map_err(error);
        self.note(4, "remove", result)
    }

    fn observe_entities(&mut self) -> Result<Vec<wit::ObservedEntity>, wit::DrawError> {
        let permissions = self.allowed()?;
        if !permissions.entity_observe {
            return Err(error(domain::DrawError {
                code: domain::ErrorCode::Denied,
                detail: "unfiltered entity observation",
            }));
        }
        self.store
            .observe_entities()
            .map(|entities| {
                entities
                    .into_iter()
                    .map(|(entity, key)| wit::ObservedEntity {
                        entity: token(entity),
                        runtime_id: key.runtime_id,
                    })
                    .collect()
            })
            .map_err(error)
    }
}

impl wit_masks::Api for NativeDrawing {
    fn create(&mut self, depth: wit_masks::DepthPolicy) -> Result<wit::Handle, wit::DrawError> {
        let depth = match depth {
            wit_masks::DepthPolicy::Test => MaskDepth::Test,
            wit_masks::DepthPolicy::Always => MaskDepth::Always,
        };
        self.changed = true;
        self.masks.create(depth).map(token).map_err(mask_error)
    }

    fn entity(&mut self, runtime_id: u64) -> Result<wit::Handle, wit::DrawError> {
        self.masks.entity(runtime_id).map(token).map_err(mask_error)
    }

    fn select(&mut self, mask: wit::Handle, entities: &[wit::Handle]) -> Result<(), wit::DrawError> {
        self.changed = true;
        self.masks
            .select(handle(mask), &entities.iter().copied().map(handle).collect::<Vec<_>>())
            .map_err(mask_error)
    }

    fn remove(&mut self, mask: wit::Handle) -> Result<(), wit::DrawError> {
        self.changed = true;
        self.masks.remove(handle(mask)).map_err(mask_error)
    }

    fn set_style(&mut self, mask: wit::Handle, appearance: Option<wit_masks::Style>) -> Result<(), wit::DrawError> {
        let rgba = |value: wit_masks::Rgba| [value.r, value.g, value.b, value.a];
        let style = appearance.map(|value| MaskStyle {
            fill: None,
            outline: rgba(value.outline),
            outline_radius: value.outline_radius,
            glow: rgba(value.glow),
            glow_radius: value.glow_radius,
        });
        self.changed = true;
        self.masks.set_style(handle(mask), style).map_err(mask_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(def: &vantage::effects::PassDef) -> render_wit::PassSpec {
        render_wit::PassSpec { name: def.name.to_owned(), order: def.order, source: def.source.to_owned(), depth: def.depth }
    }

    #[test]
    fn every_effect_shader_is_accepted_by_the_host_and_publishes_when_switched_on() {
        let mut drawing = NativeDrawing::default();
        for def in vantage::effects::PASSES {
            drawing.register_pass(&spec(&def)).unwrap_or_else(|error| panic!("{} was refused: {error}", def.name));
        }
        // Registering again with the same shader changes nothing; an unknown pass cannot be updated.
        drawing.begin();
        let first = drawing.finish().expect("the registration publishes");
        // A pass starts on until the mod updates it; the blur is the game's own and draws nothing here.
        assert_eq!(first.output.passes.len(), vantage::effects::PASSES.len() - 1);
        assert!(drawing.update_pass("nope", true, &[]).is_err());
        for def in vantage::effects::PASSES.iter().filter(|def| def.name != "vantage_fog") {
            drawing.update_pass(def.name, false, &[]).unwrap();
        }
        drawing.update_pass("vantage_fog", true, &[24.0, 96.0, 0.6, 0.5, 0.6, 0.9]).unwrap();
        drawing.begin();
        let on = drawing.finish().expect("switching passes publishes");
        assert_eq!(on.output.passes.len(), 1);
        assert_eq!(on.output.passes[0].name, "vantage_fog");
        assert!(on.output.passes[0].depth);
        drawing.begin();
        assert!(drawing.finish().is_none(), "an unchanged frame publishes nothing");
        drawing.remove_pass("vantage_fog").unwrap();
        assert!(drawing.remove_pass("vantage_fog").is_err());
    }

    #[test]
    fn a_bad_shader_or_name_is_refused() {
        let mut drawing = NativeDrawing::default();
        let bad = render_wit::PassSpec { name: "Bad Name".into(), order: 0, source: "fn effect(uv: vec2<f32>) -> vec3<f32> { return scene(uv); }".into(), depth: false };
        assert!(drawing.register_pass(&bad).is_err());
        let broken = render_wit::PassSpec { name: "broken".into(), order: 0, source: "fn effect(uv: vec2<f32>) -> vec3<f32> { return nothing; }".into(), depth: false };
        assert!(drawing.register_pass(&broken).is_err());
    }
}
