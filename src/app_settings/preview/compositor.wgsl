struct Look {
    rect: vec4f,
    clip: vec4f,
    fade: vec4<u32>,
    // Where the target begins, and its size.
    frame: vec4f,
    // Whether colours are written as they are encoded.
    wants: vec4f,
}

@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;

struct Corner {
    @builtin(position) at: vec4f,
    @location(0) share: vec2f,
}

@vertex
fn easel_vs(@builtin(vertex_index) i: u32) -> Corner {
    let share = vec2f(f32(i & 1u), f32(i >> 1u));
    let place = (look.rect.xy + share * look.rect.zw - look.frame.xy) / look.frame.zw;
    return Corner(vec4f(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0), share);
}

fn linear(v: vec3f) -> vec3f {
    return select(pow((v + 0.055) / 1.055, vec3f(2.4)), v / 12.92, v <= vec3f(0.04045));
}

@fragment
fn easel_fs(corner: Corner) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(picture));
    let place = corner.at.xy + look.frame.xy;
    var seen: vec4f;
    if (all(abs(look.rect.zw - size) < vec2f(1.0))) {
        // As large as it was drawn: every pixel as it is.
        let pixel = clamp(floor(place - round(look.rect.xy)), vec2f(0.0), size - 1.0);
        seen = textureLoad(picture, vec2i(pixel), 0);
    } else {
        seen = textureSampleLevel(picture, smooth_sampler, corner.share, 0.0);
    }
    if (look.wants.x < 0.5 && seen.a > 0.0) {
        seen = vec4f(linear(seen.rgb / seen.a) * seen.a, seen.a);
    }
    return seen * clip_alpha(place, look.clip, look.fade);
}
