//! Shapes of the Vantage-styled screens drawn with the mod menu's own tessellation (`vantage-gui`), so a rounded button,
//! its outline and an icon have the same softly blended edges here as in the menu: no stair-steps at any size.

use std::sync::Arc;

use ui::{UiBlendMode, UiMesh, UiMeshBatch, UiMeshVertex};
use ui_engine::engine::screen::PaintError;
use vantage_gui::{
    geom::Rect,
    icon_art::Art,
    style::{Border, Color, Fill, Radii},
    tess::{self, Mesh},
};

use crate::paint::{Bounds, Canvas};

/// The icon grid every converted icon sits on.
const GRID: f32 = vantage_gui::icons::GRID;

fn color([r, g, b, a]: [u8; 4]) -> Color {
    Color { r: f32::from(r) / 255.0, g: f32::from(g) / 255.0, b: f32::from(b) / 255.0, a: f32::from(a) / 255.0 }
}

fn rect(b: Bounds) -> Rect {
    Rect::new(b[0], b[1], b[2] - b[0], b[3] - b[1])
}

/// Places `mesh` (in window coordinates) on the canvas, its alpha scaled by the canvas's.
fn place(canvas: &mut Canvas<'_>, mesh: &Mesh) -> Result<(), PaintError> {
    let Some(area) = mesh.bounds() else { return Ok(()) };
    let (w, h) = (area.w.max(1e-3), area.h.max(1e-3));
    let vertices: Vec<UiMeshVertex> = mesh
        .vertices
        .iter()
        .map(|v| UiMeshVertex {
            terrain_mips: false,
            position: [(v.pos[0] - area.x) / w, (v.pos[1] - area.y) / h],
            clip_z: 0.0,
            clip_w: 1.0,
            uv: [0.5, 0.5],
            color: [v.color[0], v.color[1], v.color[2], (f32::from(v.color[3]) * canvas.alpha).round().clamp(0.0, 255.0) as u8],
            model_light: 1.0,
            overlay_color: [0.0; 4],
            style_flags: 0,
            alpha_test: false,
        })
        .collect();
    let count = mesh.indices.len() as u32;
    let built = UiMesh::new(
        vertices.into(),
        Arc::from(mesh.indices.clone()),
        Arc::from([UiMeshBatch { texture_page: canvas.solid_page, index_range: 0..count, blend: UiBlendMode::Alpha, depth_test: false, depth_write: false, alpha_cutoff: None }]),
    )
    .map_err(|_| PaintError::Tree(ui::UiError::DrawIndexOverflow))?;
    canvas.mesh([area.x, area.y, area.x + area.w, area.y + area.h], Arc::new(built))
}

/// Fills the rounded rectangle `b` with `fill` (its alpha is the fill's).
pub(crate) fn fill(canvas: &mut Canvas<'_>, b: Bounds, radius: f32, fill: [u8; 4]) -> Result<(), PaintError> {
    if fill[3] == 0 || b[2] <= b[0] || b[3] <= b[1] {
        return Ok(());
    }
    place(canvas, &tess::filled(rect(b), Radii::all(radius), Fill::Solid(color(fill))))
}

/// Fills the rounded rectangle `b` with a colour that fades from `top` to `bottom`.
pub(crate) fn fill_fade(canvas: &mut Canvas<'_>, b: Bounds, radius: f32, top: [u8; 4], bottom: [u8; 4]) -> Result<(), PaintError> {
    if b[2] <= b[0] || b[3] <= b[1] {
        return Ok(());
    }
    place(canvas, &tess::filled(rect(b), Radii::all(radius), Fill::Gradient { from: color(top), to: color(bottom), angle: 0.0 }))
}

/// Draws the outline of `b` whose opacity fades from `top` to `bottom` (0..=255, scaled onto `edge`'s alpha).
pub(crate) fn ring_fade(canvas: &mut Canvas<'_>, b: Bounds, radius: f32, width: f32, edge: [u8; 4], top: f32, bottom: f32) -> Result<(), PaintError> {
    if edge[3] == 0 || b[2] <= b[0] || b[3] <= b[1] {
        return Ok(());
    }
    let mut mesh = tess::bordered(rect(b), Radii::all(radius), Border { width, color: color(edge) });
    let span = (b[3] - b[1]).max(1e-3);
    for v in &mut mesh.vertices {
        let t = ((v.pos[1] - b[1]) / span).clamp(0.0, 1.0);
        v.color[3] = (f32::from(v.color[3]) * (top + (bottom - top) * t)).round().clamp(0.0, 255.0) as u8;
    }
    place(canvas, &mesh)
}

/// Draws the Vantage logo (or just its mark) fitted into `b`, over a soft shadow when `shadow` gives its drop in pixels
/// and its opacity.
pub(crate) fn logo(canvas: &mut Canvas<'_>, b: Bounds, part: Option<vantage_gui::logo::Part>, shadow: Option<(f32, u8)>) -> Result<(), PaintError> {
    if let Some((drop, alpha)) = shadow {
        let area = Rect::new(b[0], b[1] + drop, b[2] - b[0], b[3] - b[1]);
        place(canvas, &vantage_gui::logo::shadow(part, area, 2.5, alpha))?;
    }
    place(canvas, &vantage_gui::logo::mesh(part, rect(b), None, 1.0))
}

/// Draws the Vantage mark fitted into `b` as one flat colour, fully white for the switch that leads to the Vantage style.
pub(crate) fn mark_flat(canvas: &mut Canvas<'_>, b: Bounds, flat: [u8; 4]) -> Result<(), PaintError> {
    place(canvas, &vantage_gui::logo::mesh(Some(vantage_gui::logo::Part::Mark), rect(b), Some(flat), 1.0))
}

/// Draws the converted icon `art` over the square `b`, in `tint`.
pub(crate) fn icon(canvas: &mut Canvas<'_>, art: Art, b: Bounds, tint: [u8; 4]) -> Result<(), PaintError> {
    icon_turned(canvas, art, b, tint, 0.0)
}

/// Draws the icon turned `radians` clockwise about its middle: a chevron pointing right turned a quarter turn points
/// down, and the other way up.
pub(crate) fn icon_turned(canvas: &mut Canvas<'_>, art: Art, b: Bounds, tint: [u8; 4], radians: f32) -> Result<(), PaintError> {
    let (scale, x, y) = ((b[2] - b[0]) / GRID, b[0], b[1]);
    let (sin, cos) = radians.sin_cos();
    let turn = |p: &[f32; 2]| {
        let (dx, dy) = (p[0] - GRID / 2.0, p[1] - GRID / 2.0);
        [GRID / 2.0 + dx * cos - dy * sin, GRID / 2.0 + dx * sin + dy * cos]
    };
    let mut mesh = Mesh::default();
    for shape in art.shapes() {
        let rings: Vec<Vec<[f32; 2]>> = shape
            .iter()
            .map(|ring| ring.iter().map(|p| turn(p)).map(|p| [x + p[0] * scale, y + p[1] * scale]).collect())
            .collect();
        mesh.append(tess::path_fill_smooth(&rings, color(tint)));
    }
    place(canvas, &mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_converted_icon_tessellates_inside_its_square() {
        let mut mesh = Mesh::default();
        for shape in Art::User.shapes() {
            let rings: Vec<Vec<[f32; 2]>> = shape.iter().map(|ring| ring.iter().map(|p| [100.0 + p[0] * 2.0, 50.0 + p[1] * 2.0]).collect()).collect();
            mesh.append(tess::path_fill_smooth(&rings, color([255; 4])));
        }
        let area = mesh.bounds().expect("the icon has geometry");
        assert!(area.x >= 99.0 && area.y >= 49.0 && area.x + area.w <= 100.0 + 2.0 * GRID + 1.0 && area.y + area.h <= 50.0 + 2.0 * GRID + 1.0);
    }
}
