// The holes a surface leaves in ink, as opacity. Uniforms: where the layer starts on the board,
// points per grain, the kind of grain; then the layer's size, the strength and the nib's turn.

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + vec2<f32>(dot(q, q.yx + vec2<f32>(33.33)));
    return fract((r.x + r.y) * r.x * 7.13 + r.y);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let top = mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x);
    let low = mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x);
    return mix(top, low, u.y);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let size = vec2<f32>(rune_param(4u), rune_param(5u));
    let p = in.uv * size / max(rune_param(2u), 0.001) + vec2<f32>(rune_param(0u), rune_param(1u));
    let kind = rune_param(3u);
    let strength = rune_param(6u);
    var hole = 0.0;
    if (kind < 1.5) {
        // Paper: a fine tooth.
        hole = smoothstep(0.42, 0.72, 0.6 * noise(p * 0.9) + 0.4 * noise(p * 2.1));
    } else if (kind < 2.5) {
        // Chalk: coarse and crumbly.
        let n = 0.5 * noise(p * 0.35) + 0.3 * noise(p * 0.9) + 0.2 * noise(p * 2.6);
        hole = smoothstep(0.44, 0.58, n);
    } else if (kind < 3.5) {
        // Canvas: a weave, over and under.
        let w = abs(sin(p * 1.05));
        hole = smoothstep(0.35, 0.95, max(1.0 - w.x, 1.0 - w.y) * (0.75 + 0.5 * noise(p * 1.7)));
    } else {
        // Dry brush: long streaks along the nib's turn.
        let a = rune_param(7u);
        let q = vec2<f32>(p.x * cos(a) + p.y * sin(a), p.y * cos(a) - p.x * sin(a));
        let n = 0.65 * noise(q * vec2<f32>(0.03, 0.75)) + 0.35 * noise(q * vec2<f32>(0.12, 1.9));
        hole = smoothstep(0.42, 0.62, n);
    }
    let a = clamp(hole * strength * 1.25, 0.0, 1.0);
    return vec4<f32>(0.0, 0.0, 0.0, a);
}
