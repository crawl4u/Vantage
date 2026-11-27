//! The Vantage logo as anti-aliased geometry: the mark (two chevrons and a diamond) and the name, filled with
//! gradients, tessellated at whatever size it is drawn so its edges stay smooth.

use crate::{
    geom::Rect,
    logo_art,
    style::Color,
    tess::{self, Mesh},
};

/// Which half of the logo a layer belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    Mark,
    Name,
}

/// A gradient between two points of the logo's own space.
#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub start: [u8; 4],
    pub end: [u8; 4],
}

/// One filled shape (even-odd, outlines and their holes) and how it is painted.
#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub part: Part,
    /// Whether the layer is part of the logo's outline: an inner fill sits inside an outline layer, so its shadow
    /// would only overlap.
    pub casts_shadow: bool,
    pub rings: &'static [&'static [[f32; 2]]],
    pub paint: Paint,
}

/// The logo's width and height in its own space.
pub const SIZE: [f32; 2] = logo_art::SIZE;

/// The mark's rectangle in the logo's own space (`x0, y0, x1, y1`).
pub const MARK: [f32; 4] = logo_art::MARK;

impl Paint {
    /// The colour at `p`: the gradient is linear, so colouring every vertex of a triangle by its position gives the
    /// exact gradient across it.
    fn at(&self, p: [f32; 2]) -> [u8; 4] {
        let axis = [self.to[0] - self.from[0], self.to[1] - self.from[1]];
        let length = (axis[0] * axis[0] + axis[1] * axis[1]).max(1e-6);
        let t = (((p[0] - self.from[0]) * axis[0] + (p[1] - self.from[1]) * axis[1]) / length).clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        [mix(self.start[0], self.end[0]), mix(self.start[1], self.end[1]), mix(self.start[2], self.end[2]), 255]
    }
}

/// The geometry of `part` (or all of it) fitted into `bounds`, in the window's pixels. `tint` replaces the colours
/// with one colour (its alpha scaling each shape's), for a shadow; `alpha` fades everything.
#[must_use]
pub fn mesh(part: Option<Part>, bounds: Rect, tint: Option<[u8; 4]>, alpha: f32) -> Mesh {
    // The logo's own space for the part: all of it, or the mark's rectangle.
    let (origin, size) = match part {
        Some(Part::Mark) => ([MARK[0], MARK[1]], [MARK[2] - MARK[0], MARK[3] - MARK[1]]),
        _ => ([0.0, 0.0], SIZE),
    };
    let scale = (bounds.w / size[0]).min(bounds.h / size[1]);
    let at = [bounds.x + (bounds.w - size[0] * scale) / 2.0, bounds.y + (bounds.h - size[1] * scale) / 2.0];
    let place = |p: [f32; 2]| [at[0] + (p[0] - origin[0]) * scale, at[1] + (p[1] - origin[1]) * scale];
    let mut mesh = Mesh::default();
    for layer in logo_art::LAYERS.iter().filter(|layer| part.is_none_or(|part| layer.part == part)) {
        let rings: Vec<Vec<[f32; 2]>> = layer.rings.iter().map(|ring| ring.iter().map(|&p| place(p)).collect()).collect();
        let mut shape = tess::path_fill_smooth(&rings, Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 });
        let paint = Paint { from: place(layer.paint.from), to: place(layer.paint.to), ..layer.paint };
        for vertex in &mut shape.vertices {
            let fringe = f32::from(vertex.color[3]) / 255.0;
            let rgb = match tint {
                Some(tint) => [tint[0], tint[1], tint[2], tint[3]],
                None => paint.at(vertex.pos),
            };
            vertex.color = [rgb[0], rgb[1], rgb[2], (f32::from(rgb[3]) * fringe * alpha).round().clamp(0.0, 255.0) as u8];
        }
        mesh.append(shape);
    }
    mesh
}

/// A soft shadow of `part` (or all of it) fitted into `bounds`: each outline drawn once in black, its edge fading over
/// `feather` pixels, so nothing is drawn over anything else.
#[must_use]
pub fn shadow(part: Option<Part>, bounds: Rect, feather: f32, alpha: u8) -> Mesh {
    let (origin, size) = match part {
        Some(Part::Mark) => ([MARK[0], MARK[1]], [MARK[2] - MARK[0], MARK[3] - MARK[1]]),
        _ => ([0.0, 0.0], SIZE),
    };
    let scale = (bounds.w / size[0]).min(bounds.h / size[1]);
    let at = [bounds.x + (bounds.w - size[0] * scale) / 2.0, bounds.y + (bounds.h - size[1] * scale) / 2.0];
    let place = |p: [f32; 2]| [at[0] + (p[0] - origin[0]) * scale, at[1] + (p[1] - origin[1]) * scale];
    let mut mesh = Mesh::default();
    tess::set_feather(feather);
    for layer in logo_art::LAYERS.iter().filter(|layer| layer.casts_shadow && part.is_none_or(|part| layer.part == part)) {
        let rings: Vec<Vec<[f32; 2]>> = layer.rings.iter().map(|ring| ring.iter().map(|&p| place(p)).collect()).collect();
        mesh.append(tess::path_fill_smooth(&rings, Color { r: 0.0, g: 0.0, b: 0.0, a: f32::from(alpha) / 255.0 }));
    }
    tess::set_feather(tess::FEATHER);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_fits_its_bounds_and_the_mark_is_a_part_of_it() {
        let bounds = Rect::new(100.0, 50.0, 400.0, 200.0);
        let whole = mesh(None, bounds, None, 1.0).bounds().expect("the logo has geometry");
        assert!(whole.x >= 99.0 && whole.y >= 49.0 && whole.x + whole.w <= 501.0 && whole.y + whole.h <= 251.0);
        let mark = mesh(Some(Part::Mark), bounds, None, 1.0).bounds().expect("the mark has geometry");
        assert!(mark.w <= bounds.w + 2.0 && mark.h <= bounds.h + 2.0);
        let name = mesh(Some(Part::Name), bounds, None, 1.0).bounds().expect("the name has geometry");
        assert!(name.w > mark.w * 0.5, "the name is drawn in its own space, whole");
    }

    #[test]
    fn the_shadow_draws_each_outline_once_and_keeps_its_size() {
        let bounds = Rect::new(100.0, 100.0, 300.0, 150.0);
        let logo = mesh(None, bounds, None, 1.0).bounds().unwrap();
        let shadow = shadow(None, bounds, 3.0, 90);
        let area = shadow.bounds().unwrap();
        assert!((area.w - logo.w).abs() < 8.0 && (area.h - logo.h).abs() < 8.0, "not grown, not thinned");
        assert!(shadow.vertices.iter().all(|v| v.color[..3] == [0, 0, 0] && v.color[3] <= 90));
    }

    #[test]
    fn a_shadow_tint_replaces_every_colour_and_keeps_the_fringe() {
        let bounds = Rect::new(0.0, 0.0, 300.0, 150.0);
        let shadow = mesh(None, bounds, Some([0, 0, 0, 80]), 1.0);
        assert!(shadow.vertices.iter().all(|v| v.color[..3] == [0, 0, 0] && v.color[3] <= 80));
        assert!(shadow.vertices.iter().any(|v| v.color[3] == 0), "edges still fade out");
    }
}
