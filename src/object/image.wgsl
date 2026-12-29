// The adjustments of a picture. Uniforms: brightness, contrast, saturation and warmth, each from
// -1 to 1, then whether it is inverted.

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let c = rune_sample_srgb(in.uv);
    if (c.a <= 0.0) {
        return vec4<f32>(0.0);
    }
    var rgb = mix(c.rgb, vec3<f32>(1.0) - c.rgb, rune_param(4u));
    let warmth = rune_param(3u);
    rgb = rgb * vec3<f32>(1.0 + 0.22 * warmth, 1.0 + 0.03 * warmth, 1.0 - 0.22 * warmth);
    let light = rune_param(0u);
    rgb = select(rgb * (1.0 + light), mix(rgb, vec3<f32>(1.0), light), light > 0.0);
    rgb = (rgb - vec3<f32>(0.5)) * pow(4.0, rune_param(1u)) + vec3<f32>(0.5);
    let grey = vec3<f32>(dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722)));
    let colour = rune_param(2u);
    rgb = mix(grey, rgb, select(1.0 + colour, 1.0 + 1.5 * colour, colour > 0.0));
    return rune_from_srgb(vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), c.a));
}
