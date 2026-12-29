// The shards, or the pleats of a window that folds: triangles placed on the CPU, lit there, and coloured here.
// A second pass lays them over the layer.

struct Shard {
    @builtin(position) at: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // Shade, glint, and how brightly the edges catch the light.
    @location(1) look: vec3<f32>,
    @location(2) corner: vec3<f32>,
    // Which of the two accents it reflects.
    @location(3) tint: f32,
};

struct Look {
    cool: vec4<f32>,
    warm: vec4<f32>,
    // Alpha of everything, and whether the target takes linear light. For a window that folds, also
    // the pixels in a point and the strength of its shadow.
    all: vec4<f32>,
    // Its outline, two points in each. `gpu.rs` says how many there are.
    outline: array<vec4<f32>, (OUTLINE + 1u) / 2u>,
};

@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smooth_picture: sampler;

@vertex
fn shard_vs(
    @builtin(vertex_index) i: u32,
    @location(0) at: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) light: vec3<f32>,
    @location(3) tint: f32,
) -> Shard {
    var o: Shard;
    o.at = at;
    o.uv = uv;
    o.look = light;
    o.corner = vec3<f32>(f32(i % 3u == 0u), f32(i % 3u == 1u), f32(i % 3u == 2u));
    o.tint = tint;
    return o;
}

// The picture under one pixel. A closed pleat squeezes many of its dots into one, and picking
// single ones of them would flicker. Dots shown at their own size stay as sharp as they are.
fn squeezed(uv: vec2<f32>, right: vec2<f32>, down: vec2<f32>) -> vec3<f32> {
    let dots = vec2<f32>(textureDimensions(picture));
    let x = right * max(1.0 - 1.0 / max(length(right * dots), 1e-4), 0.0);
    let y = down * max(1.0 - 1.0 / max(length(down * dots), 1e-4), 0.0);
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 16; i++) {
        let at = (vec2<f32>(f32(i % 4), f32(i / 4)) - 1.5) / 4.0;
        sum += textureSampleLevel(picture, smooth_picture, uv + x * at.x + y * at.y, 0.0).rgb;
    }
    return sum / 16.0;
}

@fragment
fn shard_fs(in: Shard) -> @location(0) vec4<f32> {
    let right = dpdx(in.uv);
    let down = dpdy(in.uv);
    var ui = textureSample(picture, smooth_picture, in.uv).rgb;
    if (look.all.z > 0.0) {
        ui = squeezed(in.uv, right, down);
    }
    let accent = mix(look.cool.rgb, look.warm.rgb, in.tint);
    // A thin bright bevel along each side, whatever the shard's size.
    let near = in.corner / max(fwidth(in.corner), vec3<f32>(1e-5));
    let bevel = exp(-min(near.x, min(near.y, near.z)) * 0.8) * in.look.z;
    var c = ui * mix(0.45, 1.0, in.look.x);
    c += accent * bevel + mix(accent, vec3<f32>(1.0), 0.45) * in.look.y;
    return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

@group(0) @binding(0) var<uniform> lay: Look;
@group(0) @binding(1) var shards: texture_2d<f32>;

@vertex
fn lay_vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

fn corner(i: u32) -> vec2<f32> {
    let two = lay.outline[i / 2u];
    return select(two.zw, two.xy, i % 2u == 0u);
}

// The shadow around the outline, as `shadow.wgsl` draws it around the whole window.
fn shadow(p: vec2<f32>) -> f32 {
    var near = 1e9;
    for (var i = 0u; i < OUTLINE; i++) {
        let a = corner(i);
        let along = corner((i + 1u) % OUTLINE) - a;
        let t = clamp(dot(p - a, along) / max(dot(along, along), 1e-6), 0.0, 1.0);
        near = min(near, length(p - a - along * t));
    }
    return lay.all.w * 0.35 * (0.62 * exp(-near / 9.0) + 0.38 * exp(-near / 34.0));
}

@fragment
fn lay_fs(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    var c = textureLoad(shards, vec2<i32>(at.xy), 0);
    if (lay.all.y > 0.5 && c.a > 0.0) {
        let s = c.rgb / c.a;
        c = vec4<f32>(select(pow((s + 0.055) / 1.055, vec3<f32>(2.4)), s / 12.92, s <= vec3<f32>(0.04045)) * c.a, c.a);
    }
    if (lay.all.w > 0.0) {
        c.a += shadow(at.xy / lay.all.z) * (1.0 - c.a);
    }
    return c * lay.all.x;
}
