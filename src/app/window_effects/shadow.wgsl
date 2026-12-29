// The shadow of the window that breaks into shards, which `shards.wgsl` draws over this. Lengths are
// points.
//
// Uniforms: the window's rect; [how strong it is].

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let rect = u_rune.params[0];
    let half = rect.zw * 0.5;
    let past = abs(in.uv * u_rune.size - rect.xy - half) - half;
    let out = max(length(max(past, vec2<f32>(0.0))) + min(max(past.x, past.y), 0.0), 0.0);
    let drop_alpha = u_rune.params[1].x * 0.35 * (0.62 * exp(-out / 9.0) + 0.38 * exp(-out / 34.0));
    return rune_from_srgb(vec4<f32>(0.0, 0.0, 0.0, drop_alpha));
}
