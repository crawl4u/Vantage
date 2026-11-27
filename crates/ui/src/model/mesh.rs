//! Checked, texture-addressed geometry for one ordered JSON-UI model control.

use std::{fmt, mem::size_of, ops::Range, sync::Arc};

use crate::UiLimits;

use super::UiBlendMode;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiMeshVertex {
    /// Normalized node XY multiplied by W; the node's bounds supply the viewport mapping.
    pub position: [f32; 2],
    /// Homogeneous reverse-Z depth and W. Orthographic producers use W=1.
    pub clip_z: f32,
    pub clip_w: f32,
    /// Texture-page texel coordinates; model side faces retain fractional pixel centers.
    pub uv: [f32; 2],
    /// Producer-authored sRGB tint, independent of the model's native lighting.
    pub color: [u8; 4],
    /// Interpolated linear lighting; coverage paint uses this field for the border area.
    pub model_light: f32,
    /// Entity overlay RGB and mix amount, coverage paint colors, or particle source bounds
    /// (x, y, width, height) in texture-page texels.
    pub overlay_color: [f32; 4],
    pub style_flags: u16,
    /// Samples terrain mip levels when this surface becomes smaller than its source texels.
    pub terrain_mips: bool,
    pub alpha_test: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiMeshBatch {
    pub texture_page: u16,
    pub index_range: Range<u32>,
    pub blend: UiBlendMode,
    pub depth_test: bool,
    pub depth_write: bool,
    /// Sampled-texture cutoff, independent of faded vertex alpha and glyph alpha testing.
    pub alpha_cutoff: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct UiMesh {
    vertices: Arc<[UiMeshVertex]>,
    indices: Arc<[u32]>,
    batches: Arc<[UiMeshBatch]>,
    draw_vertex_count: usize,
    compact_block_vertices: bool,
    skinned: bool,
}

/// Meshes compare by contents. [`UiMesh::new`] admits only finite floats, so buffers shared
/// between two meshes are equal without reading them, as retained frames compare every drawn
/// mesh with the last frame's.
impl PartialEq for UiMesh {
    fn eq(&self, other: &Self) -> bool {
        fn same<T: PartialEq>(left: &Arc<[T]>, right: &Arc<[T]>) -> bool {
            Arc::ptr_eq(left, right) || **left == **right
        }
        same(&self.vertices, &other.vertices)
            && same(&self.indices, &other.indices)
            && same(&self.batches, &other.batches)
            && self.compact_block_vertices == other.compact_block_vertices
            && self.skinned == other.skinned
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UiMeshError {
    VertexLimit,
    IndexLimit,
    BatchLimit,
    ByteLimit,
    NonFiniteVertex,
    InvalidHomogeneousW,
    IndexOutOfBounds,
    InvalidTriangleCount,
    InvalidBatchRange,
    InvalidAlphaCutoff,
    InvalidModelLight,
}

impl fmt::Display for UiMeshError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "UI model geometry rejected: {self:?}")
    }
}

impl std::error::Error for UiMeshError {}

impl UiMesh {
    /// Uses half precision for final XY and normalized unsigned shorts for block texture vertices.
    pub fn with_compact_block_vertices(mut self) -> Self {
        self.compact_block_vertices = true;
        self
    }

    /// Whether this mesh uses the compact block vertex formats.
    pub fn uses_compact_block_vertices(&self) -> bool {
        self.compact_block_vertices
    }

    /// Builds a normal textured quad with explicit tint and blend mode.
    pub fn sprite(
        texture_page: u16,
        uv: [f32; 4],
        color: [u8; 4],
        blend: UiBlendMode,
    ) -> Result<Self, UiMeshError> {
        let vertices = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(|position| UiMeshVertex {
            terrain_mips: false,
            position,
            clip_z: 0.,
            clip_w: 1.,
            uv: [
                uv[0] + position[0] * (uv[2] - uv[0]),
                uv[1] + position[1] * (uv[3] - uv[1]),
            ],
            color,
            model_light: 1.,
            overlay_color: [0.; 4],
            style_flags: 0,
            alpha_test: false,
        });
        Self::new(
            vertices.into(),
            Arc::from([0, 1, 2, 0, 2, 3]),
            Arc::from([UiMeshBatch {
                texture_page,
                index_range: 0..6,
                blend,
                depth_test: false,
                depth_write: false,
                alpha_cutoff: None,
            }]),
        )
    }

    /// Fades the mesh out from `start` to `end` of its height (positions run 0 at the top to 1 at the bottom of its
    /// bounds): untouched above `start`, transparent from `end` down, in a straight line between. Triangles that cross
    /// either line are cut there first, so the fade is the same on every part of the mesh however large its faces are.
    #[must_use]
    pub fn with_vertical_fade(self, start: f32, end: f32) -> Self {
        if !(start.is_finite() && end.is_finite()) || end <= start {
            return self;
        }
        let mut mesh = if self.skinned || self.compact_block_vertices { self } else { self.cut_at_heights(&[start, end]) };
        let alpha = |y: f32| 1.0 - ((y - start) / (end - start)).clamp(0.0, 1.0);
        for vertex in Arc::make_mut(&mut mesh.vertices) {
            vertex.color[3] = (f32::from(vertex.color[3]) * alpha(vertex.position[1])).round() as u8;
        }
        mesh
    }

    /// The mesh with every triangle cut along the horizontal lines at `heights` (in position units), the new corners
    /// interpolated; the mesh as it was when it cannot be rebuilt.
    fn cut_at_heights(self, heights: &[f32]) -> Self {
        fn mix(a: &UiMeshVertex, b: &UiMeshVertex, t: f32) -> UiMeshVertex {
            let lerp = |x: f32, y: f32| x + (y - x) * t;
            let byte = |x: u8, y: u8| lerp(f32::from(x), f32::from(y)).round().clamp(0.0, 255.0) as u8;
            UiMeshVertex {
                position: [lerp(a.position[0], b.position[0]), lerp(a.position[1], b.position[1])],
                clip_z: lerp(a.clip_z, b.clip_z),
                clip_w: lerp(a.clip_w, b.clip_w),
                uv: [lerp(a.uv[0], b.uv[0]), lerp(a.uv[1], b.uv[1])],
                color: [byte(a.color[0], b.color[0]), byte(a.color[1], b.color[1]), byte(a.color[2], b.color[2]), byte(a.color[3], b.color[3])],
                model_light: lerp(a.model_light, b.model_light),
                overlay_color: [
                    lerp(a.overlay_color[0], b.overlay_color[0]),
                    lerp(a.overlay_color[1], b.overlay_color[1]),
                    lerp(a.overlay_color[2], b.overlay_color[2]),
                    lerp(a.overlay_color[3], b.overlay_color[3]),
                ],
                ..*a
            }
        }
        /// Cuts one triangle along `y`: the corner alone on its side, then the quad the other two make.
        fn cut(tri: [UiMeshVertex; 3], y: f32, out: &mut Vec<[UiMeshVertex; 3]>) {
            let above = tri.map(|v| v.position[1] < y);
            let count = above.iter().filter(|a| **a).count();
            if count == 0 || count == 3 {
                out.push(tri);
                return;
            }
            // Rotate so the lone corner (the one on the minority side) comes first.
            let lone = (0..3).find(|&i| above[i] == (count == 1)).unwrap_or(0);
            let (p, q, r) = (tri[lone], tri[(lone + 1) % 3], tri[(lone + 2) % 3]);
            let at = |from: &UiMeshVertex, to: &UiMeshVertex| {
                let span = to.position[1] - from.position[1];
                mix(from, to, if span.abs() < 1e-9 { 0.0 } else { (y - from.position[1]) / span })
            };
            let (pq, pr) = (at(&p, &q), at(&p, &r));
            out.push([p, pq, pr]);
            out.push([pq, q, r]);
            out.push([pq, r, pr]);
        }
        if self.batches.is_empty() {
            return self;
        }
        let mut vertices: Vec<UiMeshVertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut batches: Vec<UiMeshBatch> = Vec::new();
        for batch in self.batches.iter() {
            let mut triangles: Vec<[UiMeshVertex; 3]> = self.indices[batch.index_range.start as usize..batch.index_range.end as usize]
                .chunks_exact(3)
                .map(|tri| [self.vertices[tri[0] as usize], self.vertices[tri[1] as usize], self.vertices[tri[2] as usize]])
                .collect();
            for &y in heights {
                let mut next = Vec::with_capacity(triangles.len());
                for tri in triangles {
                    cut(tri, y, &mut next);
                }
                triangles = next;
            }
            let first = indices.len() as u32;
            for tri in triangles {
                for vertex in tri {
                    indices.push(vertices.len() as u32);
                    vertices.push(vertex);
                }
            }
            batches.push(UiMeshBatch { index_range: first..indices.len() as u32, ..batch.clone() });
        }
        match Self::new(vertices.into(), indices.into(), batches.into()) {
            Ok(mut cut) => {
                cut.compact_block_vertices = self.compact_block_vertices;
                cut
            }
            Err(_) => self,
        }
    }

    /// Fades vertex tint while retaining topology and texture bindings.
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        let opacity = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        if opacity < 1.0 {
            for vertex in Arc::make_mut(&mut self.vertices) {
                if vertex.style_flags & render_api::UI_STYLE_COVERAGE_PAINT != 0 {
                    (vertex.color, vertex.overlay_color) =
                        render_api::UiCoveragePaint::from_vertex_colors(
                            vertex.color,
                            vertex.overlay_color,
                        )
                        .with_opacity(opacity)
                        .vertex_colors();
                } else {
                    vertex.color[3] = (f32::from(vertex.color[3]) * opacity).round() as u8;
                }
            }
        }
        self
    }
    /// Checks retained and emitted geometry budgets before allocating or appending a mesh.
    pub fn check_size(vertices: usize, indices: usize, batches: usize) -> Result<(), UiMeshError> {
        if vertices > UiLimits::MAX_UI_VERTICES {
            return Err(UiMeshError::VertexLimit);
        }
        if indices > UiLimits::MAX_UI_INDICES {
            return Err(UiMeshError::IndexLimit);
        }
        // Keep source triangle references within the existing per-mesh admission cap.
        if indices > UiLimits::MAX_UI_VERTICES {
            return Err(UiMeshError::VertexLimit);
        }
        if batches > UiLimits::MAX_DRAW_BATCHES {
            return Err(UiMeshError::BatchLimit);
        }
        let bytes = vertices
            .checked_mul(size_of::<UiMeshVertex>())
            .and_then(|bytes| {
                indices
                    .checked_mul(size_of::<u32>())
                    .and_then(|indices| bytes.checked_add(indices))
            })
            .and_then(|bytes| {
                batches
                    .checked_mul(size_of::<UiMeshBatch>())
                    .and_then(|batches| bytes.checked_add(batches))
            })
            .ok_or(UiMeshError::ByteLimit)?;
        if bytes > UiLimits::MAX_DRAW_LIST_BYTES {
            return Err(UiMeshError::ByteLimit);
        }
        Ok(())
    }

    pub fn new(
        vertices: Arc<[UiMeshVertex]>,
        indices: Arc<[u32]>,
        batches: Arc<[UiMeshBatch]>,
    ) -> Result<Self, UiMeshError> {
        Self::check_size(vertices.len(), indices.len(), batches.len())?;
        if vertices.iter().any(|vertex| {
            !vertex.position.iter().all(|v| v.is_finite())
                || !vertex.clip_z.is_finite()
                || !vertex.clip_w.is_finite()
                || !vertex.uv.iter().all(|value| value.is_finite())
                || !vertex.overlay_color.iter().all(|value| value.is_finite())
        }) {
            return Err(UiMeshError::NonFiniteVertex);
        }
        if vertices.iter().any(|vertex| vertex.clip_w <= 0.0) {
            return Err(UiMeshError::InvalidHomogeneousW);
        }
        if vertices
            .iter()
            .any(|vertex| !vertex.model_light.is_finite() || vertex.model_light < 0.0)
        {
            return Err(UiMeshError::InvalidModelLight);
        }
        if indices
            .iter()
            .any(|index| *index as usize >= vertices.len())
        {
            return Err(UiMeshError::IndexOutOfBounds);
        }
        if !indices.len().is_multiple_of(3) {
            return Err(UiMeshError::InvalidTriangleCount);
        }
        let mut expected = 0;
        for batch in &*batches {
            if batch.index_range.start != expected
                || batch.index_range.end <= expected
                || batch.index_range.end as usize > indices.len()
                || !(batch.index_range.end - expected).is_multiple_of(3)
            {
                return Err(UiMeshError::InvalidBatchRange);
            }
            if batch
                .alpha_cutoff
                .is_some_and(|cutoff| !cutoff.is_finite() || !(0.0..=1.0).contains(&cutoff))
            {
                return Err(UiMeshError::InvalidAlphaCutoff);
            }
            expected = batch.index_range.end;
        }
        if expected as usize != indices.len() {
            return Err(UiMeshError::InvalidBatchRange);
        }
        let mut seen = vec![0; vertices.len()];
        let mut draw_vertex_count = 0;
        for (index, batch) in batches.iter().enumerate() {
            let generation = index + 1;
            for &source in
                &indices[batch.index_range.start as usize..batch.index_range.end as usize]
            {
                if seen[source as usize] != generation {
                    seen[source as usize] = generation;
                    draw_vertex_count += 1;
                }
            }
        }
        Ok(Self {
            vertices,
            indices,
            batches,
            draw_vertex_count,
            compact_block_vertices: false,
            skinned: false,
        })
    }

    /// Keeps model-space XYZ, a one-based bone index in W, and local normals in overlay RGB.
    /// The publication must supply a matching palette for this control's depth scope.
    pub fn skinned(
        vertices: Arc<[UiMeshVertex]>,
        indices: Arc<[u32]>,
        batches: Arc<[UiMeshBatch]>,
    ) -> Result<Self, UiMeshError> {
        let mut mesh = Self::new(vertices, indices, batches)?;
        mesh.skinned = true;
        Ok(mesh)
    }

    /// Whether the renderer applies a model palette instead of the ordinary node projection.
    pub fn is_skinned(&self) -> bool {
        self.skinned
    }

    /// Reserves each referenced vertex once per material, keeping material cutoffs independent.
    pub(super) fn draw_vertex_count(&self) -> usize {
        self.draw_vertex_count
    }

    pub fn vertices(&self) -> &[UiMeshVertex] {
        &self.vertices
    }
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }
    pub fn batches(&self) -> &[UiMeshBatch] {
        &self.batches
    }
}

#[cfg(test)]
mod fade_tests {
    use super::*;

    #[test]
    fn a_vertical_fade_keeps_the_top_and_clears_the_bottom() {
        let quad = UiMesh::sprite(0, [0., 0., 1., 1.], [255; 4], UiBlendMode::Alpha).unwrap().with_vertical_fade(0.4, 0.9);
        let alpha_at = |y: f32| quad.vertices().iter().find(|v| (v.position[1] - y).abs() < 1e-3).map(|v| v.color[3]).unwrap();
        assert_eq!(alpha_at(0.0), 255, "above the fade nothing changes");
        assert_eq!(alpha_at(1.0), 0, "past its end nothing shows");
        // A large face is cut where the fade starts, so the fade does not stretch over the whole face.
        let cut = UiMesh::sprite(0, [0., 0., 1., 1.], [255; 4], UiBlendMode::Alpha).unwrap().with_vertical_fade(0.5, 1.0);
        let at_start = cut.vertices().iter().find(|v| (v.position[1] - 0.5).abs() < 1e-3).expect("cut at the start of the fade");
        assert_eq!(at_start.color[3], 255);
        assert!(cut.vertices().iter().any(|v| (v.position[1] - 1.0).abs() < 1e-3 && v.color[3] == 0));
        let plain = UiMesh::sprite(0, [0., 0., 1., 1.], [255; 4], UiBlendMode::Alpha).unwrap();
        assert_eq!(plain.clone().with_vertical_fade(0.5, 0.5).vertices()[2].color[3], 255, "an empty range does nothing");
    }
}
