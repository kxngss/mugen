// The colour picker's surfaces. Uniforms: hue in turns, then 0 for the plane of saturation
// (across) and brightness (up), or 1 for the strip of hues.

fn hue(h: f32) -> vec3<f32> {
    let k = fract(vec3<f32>(h) + vec3<f32>(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0;
    return clamp(abs(k - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    if (rune_param(1u) > 0.5) {
        return rune_from_srgb(vec4<f32>(hue(in.uv.x), 1.0));
    }
    let tint = mix(vec3<f32>(1.0), hue(rune_param(0u)), in.uv.x);
    // Under a step of noise, so the long dark ramps do not band.
    let grain = fract(sin(dot(in.pos.xy, vec2<f32>(12.9898, 78.233))) * 43758.547) - 0.5;
    return rune_from_srgb(vec4<f32>(tint * (1.0 - in.uv.y) + vec3<f32>(grain / 255.0), 1.0));
}
