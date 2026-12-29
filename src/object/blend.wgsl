// What a layer turns into for modes that take more than one pass, or one the graphics card gets
// wrong where the layer is see-through. Uniform: which pass it is. Colours come multiplied by
// their opacity.

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let which = rune_param(0u);
    let c = rune_sample(in.uv);
    if (which < 0.5) {
        // White or, for hard light, grey under what has nothing under it.
        return vec4<f32>(vec3<f32>(c.a * rune_param(1u)), c.a);
    }
    if (which < 1.5) {
        // The darker one wins, and where there is nothing that is always the other.
        return vec4<f32>(min(c.rgb + vec3<f32>(1.0 - c.a), vec3<f32>(1.0)), c.a);
    }
    if (which < 2.5) {
        // The dark half of hard light, to multiply with.
        return vec4<f32>(min(2.0 * c.rgb, vec3<f32>(c.a)), c.a);
    }
    // The light half, to screen with.
    return vec4<f32>(max(2.0 * c.rgb - vec3<f32>(c.a), vec3<f32>(0.0)), c.a);
}
