#!/usr/bin/env python3
"""Converts icons made of stacked layers (a figure and its fading motion trail) into `crates/vantage-gui/src/layered_art.rs`.

Usage: gen_layered_art.py <runner_motion_pixel.svg> <toggle_sprint.svg> <output .rs>

The pixel-art runner is a set of staircase paths, so its outlines are used exactly as drawn (nothing is smoothed, only
collinear points are dropped). The sprint icon is a stack of three bitmaps; each is placed on the 1024 canvas, traced like
the icons of `gen_icon_art.py` and kept as its own layer with the opacity it had.
"""
import base64
import os
import re
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(__file__))
import gen_icon_art as art  # noqa: E402

CANVAS = 1024.0
SCALE = 24.0 / CANVAS


def drop_collinear(ring):
    out = []
    n = len(ring)
    for i, p in enumerate(ring):
        a, b = ring[i - 1], ring[(i + 1) % n]
        if (p[0] - a[0]) * (b[1] - p[1]) == (p[1] - a[1]) * (b[0] - p[0]):
            continue
        out.append(p)
    return out


def pixel_layers(svg):
    """(alpha, groups) per layer of the pixel-art SVG, faintest first."""
    text = open(svg, encoding="utf-8").read()
    layers = []
    # The body is the plain paths; each translated group is a trail with its own opacity.
    for m in re.finditer(r'<g opacity="([\d.]+)" transform="translate\(([-\d.]+) ([-\d.]+)\)">(.*?)</g>', text, re.S):
        layers.append((float(m.group(1)), float(m.group(2)), float(m.group(3)), m.group(4)))
    rest = re.sub(r'<g opacity="[\d.]+" transform="translate\([^)]*\)">.*?</g>', "", text, flags=re.S)
    layers.append((1.0, 0.0, 0.0, rest))
    out = []
    for alpha, dx, dy, body in sorted(layers, key=lambda l: l[0]):
        rings = []
        for d in re.findall(r'<path d="([^"]*)"', body):
            for sub in re.split(r"(?=M)", d):
                pts = [(float(x) + dx, float(y) + dy) for x, y in re.findall(r"([-\d.]+),([-\d.]+)", sub)]
                if len(pts) >= 3:
                    if pts[0] == pts[-1]:
                        pts = pts[:-1]
                    rings.append(drop_collinear(pts))
        depth = [sum(1 for j, o in enumerate(rings) if j != i and art.inside(r[0], o)) for i, r in enumerate(rings)]
        groups = []
        for i, r in enumerate(rings):
            if depth[i] % 2 == 0:
                holes = [rings[j] for j in range(len(rings)) if depth[j] == depth[i] + 1 and art.inside(rings[j][0], r)]
                groups.append([r] + holes)
        out.append((alpha, groups))
    return out


def bitmap_layers(svg, tmp):
    """(alpha, groups) per layer of an SVG that stacks embedded bitmaps."""
    text = open(svg, encoding="utf-8").read()
    images = {m.group(1): base64.b64decode(m.group(2)) for m in re.finditer(r'<image[^>]*id="(\w+)"[^>]*href="data:image/png;base64,([A-Za-z0-9+/=]+)"', text)}
    layers = []
    for tag in re.findall(r"<use[^>]*>", text):
        opacity = re.search(r'opacity: ?([\d.]+)', tag)
        layers.append((float(opacity.group(1)) if opacity else 1.0, re.search(r'href="#(\w+)"', tag).group(1), float(re.search(r' x="([\d.]+)"', tag).group(1)), float(re.search(r' y="([\d.]+)"', tag).group(1))))
    out = []
    for alpha, ident, x, y in sorted(layers, key=lambda l: l[0]):
        png = os.path.join(tmp, ident + ".png")
        open(png, "wb").write(images[ident])
        canvas = os.path.join(tmp, ident + "_canvas.png")
        subprocess.run(["magick", "-size", "1024x1024", "xc:none", png, "-geometry", f"+{int(x)}+{int(y)}", "-composite", canvas], check=True)
        px = art.render(canvas)
        out.append((alpha, art.groups_of(art.trace(px))))
    return out


def emit(name, layers, doc):
    rows = []
    for alpha, groups in layers:
        shapes = []
        for grp in groups:
            rings = ", ".join("&[" + ", ".join(f"[{p[0] * SCALE:.2f}, {p[1] * SCALE:.2f}]" for p in ring) + "]" for ring in grp)
            shapes.append(f"&[{rings}]")
        rows.append(f"    ({round(alpha * 255)}, &[{', '.join(shapes)}]),")
    return f"/// {doc}\n#[rustfmt::skip]\npub static {name}: Layered = Layered {{ layers: &[\n" + "\n".join(rows) + "\n] };\n"


def scale_pixel(layers):
    # The pixel art is on a 1024 canvas already; the bitmap layers were traced on 512 and scaled by gen_icon_art's own constant.
    return layers


TEST_BLOCK = """
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_are_faintest_first_and_stay_on_the_icon_grid() {
        for art in [&MOTION_BLUR, &MOTION_BLUR_PIXEL] {
            assert!(art.layers.len() >= 2);
            assert!(art.layers.windows(2).all(|pair| pair[0].0 < pair[1].0), "the trail is drawn before the figure");
            for (_, shapes) in art.layers {
                assert!(!shapes.is_empty());
                for point in shapes.iter().flat_map(|shape| shape.iter()).flat_map(|ring| ring.iter()) {
                    assert!((0.0..=24.0).contains(&point[0]) && (0.0..=24.0).contains(&point[1]), "{point:?} leaves the grid");
                }
            }
        }
    }
}
"""


def main():
    runner, sprint, out = sys.argv[1], sys.argv[2], sys.argv[3]
    with tempfile.TemporaryDirectory() as tmp:
        sprint_layers = bitmap_layers(sprint, tmp)
    # `groups_of` works on the 512 render, so its points are in 512 units: bring them to the 1024 canvas.
    sprint_layers = [(a, [[[(p[0] * 2, p[1] * 2) for p in ring] for ring in grp] for grp in groups]) for a, groups in sprint_layers]
    text = (
        "//! Icons made of stacked layers, a figure over its fading trail, on the 24 by 24 icon grid. Generated by\n"
        "//! `tools/vantage-brand/gen_layered_art.py` from supplied artwork; do not edit by hand.\n\n"
        "use crate::icon_art::Shape;\n\n"
        "/// An icon of layers drawn faintest first: each is an opacity (0 to 255) and its solid shapes.\n"
        "#[derive(Debug, PartialEq)]\npub struct Layered {\n    pub layers: &'static [(u8, &'static [Shape])],\n}\n\n"
        "/// The shapes hold no NaN, so equality is total.\nimpl Eq for Layered {}\n\n"
        + emit("MOTION_BLUR_PIXEL", pixel_layers(runner), "The pixel-art runner with a trail, the motion blur icon in the pixel style.")
        + "\n"
        + emit("MOTION_BLUR", sprint_layers, "The smooth runner with a trail, the motion blur icon.")
        + TEST_BLOCK
    )
    open(out, "w", newline="\n").write(text)


if __name__ == "__main__":
    main()
