import bevy_render::view::View;
import render::lighting::{actor_light_colour, tint_to_gamma, tint_to_linear};

struct Particle {
    center_light: vec4<f32>,
    axis_x: vec4<f32>,
    axis_y: vec4<f32>,
    uv: vec4<f32>,
    texture_bounds: vec4<f32>,
    color: vec4<f32>,
    // World displacement over the last simulation step.
    motion: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> particles: array<Particle>;
@group(0) @binding(2) var atlas: texture_2d<f32>;
@group(0) @binding(3) var atlas_sampler: sampler;
// x: how many frames of its own motion a blended particle is smeared across; zero leaves particles as they are.
@group(0) @binding(4) var<uniform> blur: vec4<f32>;

// Taps along the smear; few enough to stay cheap, close enough that each reads as one crisp copy.
const SMEAR_TAPS: i32 = 8;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) alpha_test: f32,
    @location(3) @interpolate(flat) texture_bounds: vec4<f32>,
    // The point on the particle's own quad, -1 to 1, and how far it travelled over the exposure in those units.
    @location(4) corner: vec2<f32>,
    @location(5) @interpolate(flat) travel: vec2<f32>,
    @location(6) @interpolate(flat) uv_rect: vec4<f32>,
}

@vertex
fn particle_vertex(
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
) -> VertexOutput {
    var corners = array<vec2<f32>, 6>(
        vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
        vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0),
    );
    let particle = particles[instance_index];
    var corner = corners[vertex_index];
    // Cutouts write depth and test coverage, so only blended and additive particles are smeared.
    var travel = vec2(0.0);
    if (blur.x > 0.0 && particle.axis_x.w < 0.5) {
        let along_x = dot(particle.axis_x.xyz, particle.axis_x.xyz);
        let along_y = dot(particle.axis_y.xyz, particle.axis_y.xyz);
        if (along_x > 1.0e-10 && along_y > 1.0e-10) {
            // Where the particle was `blur.x` frames ago, in the units of its own quad.
            travel = vec2(
                dot(particle.motion.xyz, particle.axis_x.xyz) / along_x,
                dot(particle.motion.xyz, particle.axis_y.xyz) / along_y,
            ) * blur.x;
            // The quad grows to cover every place the particle passed through.
            corner = vec2(
                select(1.0 - min(travel.x, 0.0), -1.0 - max(travel.x, 0.0), corner.x < 0.0),
                select(1.0 - min(travel.y, 0.0), -1.0 - max(travel.y, 0.0), corner.y < 0.0),
            );
        }
    }
    let world_position = particle.center_light.xyz
        + particle.axis_x.xyz * corner.x
        + particle.axis_y.xyz * corner.y;
    var out: VertexOutput;
    out.position = view.clip_from_world * vec4(world_position, 1.0);
    out.corner = corner;
    out.travel = travel;
    out.uv_rect = particle.uv;
    out.uv = vec2(
        particle.uv.x + (corner.x * 0.5 + 0.5) * particle.uv.z,
        particle.uv.y + (0.5 - corner.y * 0.5) * particle.uv.w,
    );
    var light = vec3(1.0);
    if (particle.axis_y.w > 0.5) {
        light = actor_light_colour(u32(particle.center_light.w));
    }
    out.color = vec4(particle.color.rgb * light, particle.color.a);
    out.alpha_test = particle.axis_x.w;
    out.texture_bounds = particle.texture_bounds;
    return out;
}

// The atlas colour at a point on the particle's quad, bounds-clamped as a still particle is.
fn quad_texel(point: vec2<f32>, in: VertexOutput) -> vec4<f32> {
    var uv = vec2(
        in.uv_rect.x + (point.x * 0.5 + 0.5) * in.uv_rect.z,
        in.uv_rect.y + (0.5 - point.y * 0.5) * in.uv_rect.w,
    );
    if (all(in.texture_bounds.zw > vec2(0.0))) {
        let half_texel = vec2(0.5) / vec2<f32>(textureDimensions(atlas));
        uv = clamp(uv, in.texture_bounds.xy + half_texel,
            in.texture_bounds.xy + in.texture_bounds.zw - half_texel);
    }
    return tint_to_gamma(textureSample(atlas, atlas_sampler, uv));
}

@fragment
fn particle_fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    if (any(in.travel != vec2(0.0))) {
        // The average of the particle's own quad at evenly spaced points back along its path: coverage where only some
        // of them reach this pixel, so the ends fade as a recording averaged from a few sharp frames would.
        var colour = vec3(0.0);
        var alpha = 0.0;
        for (var tap = 0; tap < SMEAR_TAPS; tap++) {
            let along = (f32(tap) + 0.5) / f32(SMEAR_TAPS);
            let point = in.corner + in.travel * along;
            if (all(abs(point) <= vec2(1.0))) {
                let texel = quad_texel(point, in) * in.color;
                colour += texel.rgb * texel.a;
                alpha += texel.a;
            }
        }
        alpha = alpha / f32(SMEAR_TAPS);
        if (alpha < 0.01) {
            discard;
        }
        return tint_to_linear(vec4(colour / (alpha * f32(SMEAR_TAPS)), alpha));
    }
    var uv = in.uv;
    if (all(in.texture_bounds.zw > vec2(0.0))) {
        let half_texel = vec2(0.5) / vec2<f32>(textureDimensions(atlas));
        uv = clamp(uv, in.texture_bounds.xy + half_texel,
            in.texture_bounds.xy + in.texture_bounds.zw - half_texel);
    }
    let texel = tint_to_gamma(textureSample(atlas, atlas_sampler, uv));
    var colour = texel * in.color;
    if (in.alpha_test > 0.5) {
        // Cutout: the texture decides coverage, the tint's alpha is ignored.
        if (texel.a < 0.5) {
            discard;
        }
        colour.a = 1.0;
    }
    if (colour.a < 0.01) {
        discard;
    }
    return tint_to_linear(colour);
}
