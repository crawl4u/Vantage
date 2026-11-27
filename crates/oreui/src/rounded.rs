//! Rounded, softly edged rectangles for the Vantage-styled screens: a filled one and an outline, built as meshes so the
//! corners are round at any size and the edge is blended over a pixel instead of stepping.

use std::sync::Arc;

use ui::{UiBlendMode, UiMesh, UiMeshBatch, UiMeshVertex};
use ui_engine::engine::screen::PaintError;

use crate::paint::{Bounds, Canvas};

/// Width of the blended edge, in logical pixels.
const FEATHER: f32 = 1.0;
/// Segments along each quarter of a corner.
const STEPS: usize = 10;

/// The outline of a rounded rectangle `b` with corner `radius`, grown by `grow` all round, as points in order.
fn outline(b: Bounds, radius: f32, grow: f32) -> Vec<[f32; 2]> {
    let r = (radius + grow).max(0.0).min((b[2] - b[0]) / 2.0 + grow).min((b[3] - b[1]) / 2.0 + grow);
    let [l, t, rt, bt] = [b[0] - grow, b[1] - grow, b[2] + grow, b[3] + grow];
    let corners = [([rt - r, t + r], -90.0_f32), ([rt - r, bt - r], 0.0), ([l + r, bt - r], 90.0), ([l + r, t + r], 180.0)];
    let mut points = Vec::with_capacity(corners.len() * (STEPS + 1));
    for (centre, start) in corners {
        for step in 0..=STEPS {
            let angle = (start + 90.0 * step as f32 / STEPS as f32).to_radians();
            points.push([centre[0] + r * angle.cos(), centre[1] + r * angle.sin()]);
        }
    }
    points
}

/// A mesh over `area` from loops of points that carry their own alpha, joined by strips (and capped with a fan when
/// `cap` holds the centre).
fn build(canvas: &Canvas<'_>, area: Bounds, rgb: [u8; 3], alpha: f32, loops: &[(Vec<[f32; 2]>, f32)], fan: Option<[f32; 2]>) -> Option<Arc<UiMesh>> {
    let (w, h) = (area[2] - area[0], area[3] - area[1]);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let vertex = |p: [f32; 2], a: f32| UiMeshVertex {
        terrain_mips: false,
        position: [(p[0] - area[0]) / w, (p[1] - area[1]) / h],
        clip_z: 0.0,
        clip_w: 1.0,
        uv: [0.5, 0.5],
        color: [rgb[0], rgb[1], rgb[2], (255.0 * a * alpha * canvas.alpha).round().clamp(0.0, 255.0) as u8],
        model_light: 1.0,
        overlay_color: [0.0; 4],
        style_flags: 0,
        alpha_test: false,
    };
    let mut vertices = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut starts = Vec::new();
    if let Some(centre) = fan {
        vertices.push(vertex(centre, loops[0].1));
    }
    for (points, a) in loops {
        starts.push(vertices.len() as u32);
        vertices.extend(points.iter().map(|p| vertex(*p, *a)));
    }
    let n = loops[0].0.len() as u32;
    if fan.is_some() {
        for i in 0..n {
            indices.extend([0, starts[0] + i, starts[0] + (i + 1) % n]);
        }
    }
    for pair in starts.windows(2) {
        for i in 0..n {
            let next = (i + 1) % n;
            indices.extend([pair[0] + i, pair[1] + i, pair[0] + next, pair[0] + next, pair[1] + i, pair[1] + next]);
        }
    }
    let count = indices.len() as u32;
    UiMesh::new(
        vertices.into(),
        indices.into(),
        Arc::from([UiMeshBatch { texture_page: canvas.solid_page, index_range: 0..count, blend: UiBlendMode::Alpha, depth_test: false, depth_write: false, alpha_cutoff: None }]),
    )
    .ok()
    .map(Arc::new)
}

/// Fills the rounded rectangle `b` with `color` (its alpha is the fill's).
pub(crate) fn fill(canvas: &mut Canvas<'_>, b: Bounds, radius: f32, color: [u8; 4]) -> Result<(), PaintError> {
    if color[3] == 0 || b[2] <= b[0] || b[3] <= b[1] {
        return Ok(());
    }
    let area = [b[0] - FEATHER, b[1] - FEATHER, b[2] + FEATHER, b[3] + FEATHER];
    let loops = [(outline(b, radius, -FEATHER * 0.5), 1.0), (outline(b, radius, FEATHER * 0.5), 0.0)];
    let centre = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    if let Some(mesh) = build(canvas, area, [color[0], color[1], color[2]], f32::from(color[3]) / 255.0, &loops, Some(centre)) {
        canvas.mesh(area, mesh)?;
    }
    Ok(())
}

/// Draws the outline of the rounded rectangle `b`, `width` thick, centred on its edge.
pub(crate) fn ring(canvas: &mut Canvas<'_>, b: Bounds, radius: f32, width: f32, color: [u8; 4]) -> Result<(), PaintError> {
    if color[3] == 0 || b[2] <= b[0] || b[3] <= b[1] {
        return Ok(());
    }
    let reach = width / 2.0 + FEATHER;
    let area = [b[0] - reach, b[1] - reach, b[2] + reach, b[3] + reach];
    let half = width / 2.0;
    let loops = [
        (outline(b, radius, half + FEATHER * 0.5), 0.0),
        (outline(b, radius, half - FEATHER * 0.5), 1.0),
        (outline(b, radius, -half + FEATHER * 0.5), 1.0),
        (outline(b, radius, -half - FEATHER * 0.5), 0.0),
    ];
    if let Some(mesh) = build(canvas, area, [color[0], color[1], color[2]], f32::from(color[3]) / 255.0, &loops, None) {
        canvas.mesh(area, mesh)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_outline_has_four_round_corners_inside_its_bounds() {
        let points = outline([10.0, 20.0, 110.0, 70.0], 8.0, 0.0);
        assert_eq!(points.len(), 4 * (STEPS + 1));
        assert!(points.iter().all(|p| (10.0..=110.0).contains(&p[0]) && (20.0..=70.0).contains(&p[1])));
        // The corners are cut: no point sits on the corner of the rectangle itself.
        assert!(!points.iter().any(|p| (p[0] - 10.0).abs() < 0.01 && (p[1] - 20.0).abs() < 0.01));
    }

    #[test]
    fn a_radius_larger_than_the_box_is_a_pill() {
        let points = outline([0.0, 0.0, 100.0, 20.0], 50.0, 0.0);
        assert!(points.iter().all(|p| (0.0..=100.0).contains(&p[0]) && (0.0..=20.0).contains(&p[1])));
    }
}
