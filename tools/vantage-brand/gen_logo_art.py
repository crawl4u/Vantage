#!/usr/bin/env python3
"""Converts the Vantage logo (logo/mark.svg and logo/word.svg, cut from banner-lockup-transparent.svg) into
`crates/vantage-gui/src/logo_art.rs`: filled outlines with gradient paints, so the title screen can draw the logo as
anti-aliased geometry at any size instead of scaling a bitmap.

Usage: gen_logo_art.py <logo dir> <output .rs>

Strokes become two filled outlines (the shape grown by half the stroke in the stroke paint, the shape shrunk by half
in the fill paint), which is what a miter-joined stroke looks like.
"""
import math
import re
import sys

STEPS = 20
MITER_LIMIT = 6.0


def parse_path(d):
    """Subpaths of an absolute path with M, L, H, V, C, Q and Z, curves flattened."""
    tokens = re.findall(r"[MLHVCQZ]|-?\d*\.?\d+(?:e-?\d+)?", d)
    rings, cur, pos, i = [], [], (0.0, 0.0), 0
    cmd = None

    def num():
        nonlocal i
        v = float(tokens[i])
        i += 1
        return v

    while i < len(tokens):
        if re.match(r"[MLHVCQZ]", tokens[i]):
            cmd = tokens[i]
            i += 1
            if cmd == "Z":
                if cur:
                    rings.append(cur)
                cur = []
                continue
        if cmd == "M":
            if cur:
                rings.append(cur)
            pos = (num(), num())
            cur = [pos]
            cmd = "L"
        elif cmd == "L":
            pos = (num(), num())
            cur.append(pos)
        elif cmd == "H":
            pos = (num(), pos[1])
            cur.append(pos)
        elif cmd == "V":
            pos = (pos[0], num())
            cur.append(pos)
        elif cmd == "C":
            p1, p2, p3 = (num(), num()), (num(), num()), (num(), num())
            for k in range(1, STEPS + 1):
                t = k / STEPS
                u = 1 - t
                cur.append((u**3 * pos[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t**3 * p3[0],
                            u**3 * pos[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t**3 * p3[1]))
            pos = p3
        elif cmd == "Q":
            p1, p2 = (num(), num()), (num(), num())
            for k in range(1, STEPS // 2 + 1):
                t = k / (STEPS // 2)
                u = 1 - t
                cur.append((u * u * pos[0] + 2 * u * t * p1[0] + t * t * p2[0], u * u * pos[1] + 2 * u * t * p1[1] + t * t * p2[1]))
            pos = p2
    if cur:
        rings.append(cur)
    return rings


def area(ring):
    n = len(ring)
    return sum(ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1] for i in range(n)) / 2


def dedupe(ring):
    out = []
    for p in ring:
        if not out or math.hypot(p[0] - out[-1][0], p[1] - out[-1][1]) > 1e-6:
            out.append(p)
    if len(out) > 1 and math.hypot(out[0][0] - out[-1][0], out[0][1] - out[-1][1]) < 1e-6:
        out.pop()
    return out


def offset(ring, d):
    """The ring moved `d` outward (inward when negative) with mitered corners."""
    ring = dedupe(ring)
    sign = 1.0 if area(ring) > 0 else -1.0
    n = len(ring)

    def normal(p, q):
        dx, dy = q[0] - p[0], q[1] - p[1]
        length = math.hypot(dx, dy) or 1.0
        return (dy / length * sign, -dx / length * sign)

    out = []
    for i in range(n):
        a, b, c = ring[i - 1], ring[i], ring[(i + 1) % n]
        n1, n2 = normal(a, b), normal(b, c)
        dot = n1[0] * n2[0] + n1[1] * n2[1]
        k = min(1.0 / max(1e-6, 1 + dot), MITER_LIMIT)
        out.append((b[0] + (n1[0] + n2[0]) * k * d, b[1] + (n1[1] + n2[1]) * k * d))
    return out


def clip_half(ring, axis, value, keep_less):
    """Sutherland-Hodgman clip against p[axis] <= value (or >=)."""
    out = []
    inside = (lambda p: p[axis] <= value) if keep_less else (lambda p: p[axis] >= value)
    for i, p in enumerate(ring):
        q = ring[(i + 1) % len(ring)]
        if inside(p):
            out.append(p)
        if inside(p) != inside(q):
            t = (value - p[axis]) / (q[axis] - p[axis])
            out.append((p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t))
    return out


def affine(m, p):
    return (m[0] * p[0] + m[2] * p[1] + m[4], m[1] * p[0] + m[3] * p[1] + m[5])


def compose(outer, inner):
    return [outer[0] * inner[0] + outer[2] * inner[1], outer[1] * inner[0] + outer[3] * inner[1],
            outer[0] * inner[2] + outer[2] * inner[3], outer[1] * inner[2] + outer[3] * inner[3],
            outer[0] * inner[4] + outer[2] * inner[5] + outer[4], outer[1] * inner[4] + outer[3] * inner[5] + outer[5]]


def hexc(h):
    return [int(h[i:i + 2], 16) for i in (1, 3, 5)] + [255]


def bbox(rings):
    xs = [p[0] for r in rings for p in r]
    ys = [p[1] for r in rings for p in r]
    return min(xs), min(ys), max(xs), max(ys)


def gradient(rings, vector, c0, c1, m):
    """A gradient across the bounding box of `rings` (in their own space), moved into place by `m`."""
    x0, y0, x1, y1 = bbox(rings)

    def at(t):
        return affine(m, (x0 + (x1 - x0) * t[0], y0 + (y1 - y0) * t[1]))

    return {"from": at(vector[0]), "to": at(vector[1]), "c0": hexc(c0), "c1": hexc(c1)}


def main():
    src, out = sys.argv[1], sys.argv[2]
    layers = []  # (part, rings, paint) in the svgs' own units
    # The mark: two chevrons and a diamond.
    root = [0.6147658730158729, 0, 0, 0.6147658730158729, 264.02182539682536, 127.0468253968254]
    chev = parse_path("M60 80 H150 C162 170 182 240 200 298 C152 255 90 180 60 80 Z")
    stroke = 10.0
    for local, keep_less in (([1, 0, 0, 1, 0, 0], True), ([-1, 0, 0, 1, 400, 0], True)):
        m = compose(root, local)
        # The artwork clips each half at the centre line (x <= 200.4 in the shape's own space).
        outer = [clip_half(offset(r, stroke / 2), 0, 200.4, keep_less) for r in chev]
        inner = [offset(r, -stroke / 2) for r in chev]
        g_stroke = gradient(chev, ((0, 0), (1, 1)), "#7DD3FC", "#6366F1", m)
        g_fill = gradient(chev, ((0, 0), (0, 1)), "#5B3FD9", "#2F2A9C", m)
        layers.append(("mark", [[affine(m, p) for p in r] for r in outer], g_stroke, True))
        layers.append(("mark", [[affine(m, p) for p in r] for r in inner], g_fill, False))
    c, s = math.cos(math.pi / 4), math.sin(math.pi / 4)
    dm = compose(root, compose([1, 0, 0, 1, 200, 122], [c, s, -s, c, 0, 0]))
    square = [(-21.0, -21.0), (21.0, -21.0), (21.0, 21.0), (-21.0, 21.0)]
    layers.append(("mark", [[affine(dm, p) for p in offset(square, 4.0)]], gradient([square], ((0, 0), (1, 1)), "#FFE9A8", "#FFC93C", dm), True))
    layers.append(("mark", [[affine(dm, p) for p in offset(square, -4.0)]], gradient([square], ((0, 0), (0, 1)), "#FFC83D", "#F2A900", dm), False))
    # The name.
    d = re.search(r' d="([^"]+)"', open(src + "/word.svg", encoding="utf-8").read()).group(1)
    word = parse_path(d)
    layers.append(("word", word, gradient(word, ((0, 0), (1, 0)), "#A5B4FC", "#7DD3FC", [1, 0, 0, 1, 0, 0]), True))
    # Stack the mark over the name, in units where the name is 1000 wide.
    mark_box = bbox([r for p, rings, _, _ in layers if p == "mark" for r in rings])
    word_box = bbox(word)
    unit = 1000.0 / (word_box[2] - word_box[0])
    mark_w = 0.37 * 1000.0
    mark_scale = mark_w / (mark_box[2] - mark_box[0])
    mark_h = (mark_box[3] - mark_box[1]) * mark_scale
    gap = 0.075 * 1000.0
    word_h = (word_box[3] - word_box[1]) * unit
    size = (1000.0, mark_h + gap + word_h)

    def place(part, p):
        if part == "mark":
            return ((p[0] - mark_box[0]) * mark_scale + (1000.0 - mark_w) / 2, (p[1] - mark_box[1]) * mark_scale)
        return ((p[0] - word_box[0]) * unit, (p[1] - word_box[1]) * unit + mark_h + gap)

    rust = ["// Generated by tools/vantage-brand/gen_logo_art.py from tools/vantage-brand/logo; do not edit.", "",
            "use crate::logo::{Layer, Paint, Part};", ""]
    rust.append(f"pub const SIZE: [f32; 2] = [{size[0]:.2f}, {size[1]:.2f}];")
    mx0 = (1000.0 - mark_w) / 2
    rust.append(f"pub const MARK: [f32; 4] = [{mx0:.2f}, 0.0, {mx0 + mark_w:.2f}, {mark_h:.2f}];")
    rust.append("")
    rust.append("pub static LAYERS: &[Layer] = &[")
    for part, rings, paint, casts in layers:
        rust.append("    Layer {")
        rust.append(f"        part: Part::{'Mark' if part == 'mark' else 'Name'},")
        rust.append(f"        casts_shadow: {'true' if casts else 'false'},")
        rust.append("        rings: &[")
        for r in rings:
            r = dedupe([place(part, p) for p in r])
            if len(r) < 3:
                continue
            pts = ", ".join(f"[{p[0]:.2f}, {p[1]:.2f}]" for p in r)
            rust.append(f"            &[{pts}],")
        rust.append("        ],")
        f0, f1 = place(part, paint["from"]), place(part, paint["to"])
        rust.append(f"        paint: Paint {{ from: [{f0[0]:.2f}, {f0[1]:.2f}], to: [{f1[0]:.2f}, {f1[1]:.2f}], start: {paint['c0']}, end: {paint['c1']} }},")
        rust.append("    },")
    rust.append("];")
    open(out, "w", encoding="utf-8").write("\n".join(rust) + "\n")
    print(len(layers), "layers; size", size)


main()
