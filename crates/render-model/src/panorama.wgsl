// The menu panorama: each pixel's view ray picks a cube face and samples it,
// which is the same image as rasterizing the cube from its centre.

struct Panorama {
    // yaw, pitch (radians), tan(half vertical fov), aspect (width / height)
    view: vec4<f32>,
    // overlay tint, straight alpha
    tint: vec4<f32>,
    // blur radius in clip-space units (0 is sharp), then three spare
    effect: vec4<f32>,
}

@group(0) @binding(0) var<uniform> panorama: Panorama;
@group(0) @binding(1) var faces: texture_2d_array<f32>;
@group(0) @binding(2) var face_sampler: sampler;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn panorama_vertex(@builtin(vertex_index) index: u32) -> VertexOutput {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: VertexOutput;
    out.position = vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(corner.x, 1.0 - corner.y);
    return out;
}

// Face order follows the pack: 0 front (-Z), 1 right (+X), 2 back (+Z),
// 3 left (-X), 4 top (+Y), 5 bottom (-Y); each face is seen from inside.
fn face_uv(dir: vec3<f32>) -> vec3<f32> {
    let a = abs(dir);
    if a.y >= a.x && a.y >= a.z {
        // Top's lower edge and bottom's upper edge meet the front face.
        if dir.y > 0.0 {
            return vec3<f32>(dir.x / a.y, -dir.z / a.y, 4.0);
        }
        return vec3<f32>(dir.x / a.y, dir.z / a.y, 5.0);
    }
    if a.x >= a.z {
        if dir.x > 0.0 {
            return vec3<f32>(dir.z / a.x, -dir.y / a.x, 1.0);
        }
        return vec3<f32>(-dir.z / a.x, -dir.y / a.x, 3.0);
    }
    if dir.z < 0.0 {
        return vec3<f32>(dir.x / a.z, -dir.y / a.z, 0.0);
    }
    return vec3<f32>(-dir.x / a.z, -dir.y / a.z, 2.0);
}

fn sample_dir(dir: vec3<f32>) -> vec3<f32> {
    let face = face_uv(dir);
    let uv = face.xy * 0.5 + vec2<f32>(0.5, 0.5);
    return textureSampleLevel(faces, face_sampler, uv, i32(face.z), 0.0).rgb;
}

// The view ray of a clip-space point.
fn ray_at(ndc: vec2<f32>) -> vec3<f32> {
    let yaw = panorama.view.x;
    let pitch = panorama.view.y;
    var dir = vec3<f32>(ndc.x * panorama.view.z * panorama.view.w, ndc.y * panorama.view.z, -1.0);
    let cp = cos(pitch);
    let sp = sin(pitch);
    dir = vec3<f32>(dir.x, dir.y * cp - dir.z * sp, dir.y * sp + dir.z * cp);
    let cy = cos(yaw);
    let sy = sin(yaw);
    return vec3<f32>(dir.x * cy - dir.z * sy, dir.y, dir.x * sy + dir.z * cy);
}

@fragment
fn panorama_fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let radius = panorama.effect.x;
    var color = sample_dir(ray_at(ndc));
    if radius > 0.0 {
        // A spiral of taps turned a different amount at every pixel, weighted toward the middle: the copies of a plain
        // spiral blend into a fine, even grain, which reads as a smooth blur.
        let noise = fract(52.9829189 * fract(dot(in.position.xy, vec2<f32>(0.06711056, 0.00583715))));
        var sum = color;
        var weight = 1.0;
        for (var i = 1; i < 64; i = i + 1) {
            let t = f32(i) / 64.0;
            let angle = f32(i) * 2.39996323 + noise * 6.2831853;
            let tap = exp(-2.2 * t);
            let offset = vec2<f32>(cos(angle), sin(angle)) * sqrt(t) * radius;
            sum = sum + tap * sample_dir(ray_at(ndc + vec2<f32>(offset.x / panorama.view.w, offset.y)));
            weight = weight + tap;
        }
        color = sum / weight;
    }
    let tinted = mix(color, panorama.tint.rgb, panorama.tint.a);
    return vec4<f32>(tinted, 1.0);
}
