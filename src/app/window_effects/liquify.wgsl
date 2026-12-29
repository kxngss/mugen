// The window as a sheet of liquid. It is made of round drops, so large at first that they are one
// sheet as wide as the window; as they shrink, holes open between them, the necks that are left
// snap and each drop draws up around its middle. Lengths are points, counted from the window's
// middle. The constants are in `liquify.rs`.

struct Look {
    // The window's middle on the layer, and half its size.
    window: vec4<f32>,
    // Where it was clicked, from the window's middle; drops in a row, and rows.
    from_: vec4<f32>,
    // The way to the farthest corner, seconds, pixels in a point, and whether there is a shadow.
    now: vec4<f32>,
    // Whether the target takes linear light.
    target_: vec4<f32>,
    // The drops, row by row: the middle and the radius of each.
    drops: array<vec4<f32>, MOST>,
};

@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smooth_picture: sampler;

const SAMPLES: i32 = 8;
const LIFE: f32 = SECONDS - LAG;

@vertex
fn lay_vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

// How far along its life the liquid at `p` is: 0 until the swell comes, 1 when it is gone.
fn age(p: vec2<f32>) -> f32 {
    let away = min(length(p - look.from_.xy) / look.now.x, 1.0);
    return clamp((look.now.y - LAG * away) / LIFE, 0.0, 1.0);
}

// Slow eddies, the small ones riding on the large ones. Nothing folds over.
fn swim(p: vec2<f32>, by: f32, turn: f32) -> vec2<f32> {
    var q = p;
    q += by * sin(q.yx * vec2<f32>(0.0125, 0.0112) + vec2<f32>(0.7, 2.1) + turn);
    q += 0.50 * by * sin(q.yx * vec2<f32>(0.0231, -0.0256) + vec2<f32>(4.2, 1.3) - 1.4 * turn);
    q += 0.22 * by * sin(q.yx * vec2<f32>(-0.0473, 0.0441) + vec2<f32>(2.6, 5.4) + 1.9 * turn);
    return q;
}

@fragment
fn liquify_fs(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let scale = look.now.z;
    let p = pixel.xy / scale - look.window.xy;
    let half_ = look.window.zw;
    let t = look.now.y;
    let u = age(p);
    let wet = smoothstep(0.0, 0.55, u);

    // The swell: a rise that runs outward and pushes what is under it ahead.
    let away = p - look.from_.xy;
    let far = length(away);
    // Nothing is pushed right under the click, or it would tear there.
    let ahead = away / (far + 60.0);
    let wide = 0.13 * look.now.x;
    let s = (t / LAG * (look.now.x + 2.0 * wide) - wide - far) / wide;
    let crest = exp(-s * s) * smoothstep(0.0, 0.03, t);

    // Where on the liquid this is, before it swayed and sank.
    var q = p - ahead * SWELL * crest;
    q.y -= SINK * u * u;
    // Drops of their own no longer sway: they turn round.
    q = swim(q, SWAY * wet * (1.0 - 0.8 * smoothstep(0.45, 0.85, u)), 5.0 * u);

    let cell = 2.0 * half_ / look.from_.zw;
    let size = sqrt(cell.x * cell.y);
    // The window's own edge, with corners that round off.
    let corner = min(0.55 * size * wet, min(half_.x, half_.y));
    let past = abs(q) - half_ + corner;
    let side = select(vec2<f32>(-1.0), vec2<f32>(1.0), q >= vec2<f32>(0.0));
    let edge = length(max(past, vec2<f32>(0.0))) + min(max(past.x, past.y), 0.0) - corner;
    var edge_way = select(vec2<f32>(0.0, side.y), vec2<f32>(side.x, 0.0), past.x > past.y);
    if (past.x > 0.0 && past.y > 0.0) {
        edge_way = normalize(past) * side;
    }

    // The drops around here.
    let base = clamp(floor((q + half_) / cell), vec2<f32>(0.0), look.from_.zw - 1.0);
    let soft = size * mix(0.05, 0.16, wet);
    var sum = 0.0;
    var all = 1e-5;
    // No drop is closer than the window, which is taken as the measure so that nothing overflows.
    let lead = max(edge, 0.0);
    var way = vec2<f32>(0.0);
    var lean = vec2<f32>(0.0);
    var draw = vec2<f32>(0.0);
    var body = 0.0;
    for (var i = 0; i < 9; i++) {
        let at = base + vec2<f32>(f32(i % 3), f32(i / 3)) - 1.0;
        if (any(at < vec2<f32>(0.0)) || any(at >= look.from_.zw)) {
            continue;
        }
        let drop_ = look.drops[u32(at.y * look.from_.z + at.x)];
        let round_ = drop_.z;
        let to = q - drop_.xy;
        let long = max(length(to), 1e-3);
        let d = long - round_;
        let w = exp((lead - d) / soft);
        let out = min(long / max(round_, 1.0), 1.0);
        sum += w;
        way += w * to / long;
        // What is on the drops goes over from one to the next more gently than their outline.
        // One that is far away or gone has no say, and loses it without a jump.
        let near = max(1.0 - dot(to, to) / (1.21 * size * size), 0.0);
        let v = near * near * smoothstep(0.0, 0.12 * size, round_) * exp((lead - d) / (2.4 * soft));
        all += v;
        lean += v * to / long * (out * out * out * out);
        draw += v * to * clamp(0.62 * size / max(round_, 1.0) - 1.0, 0.0, 1.6);
        body += w * smoothstep(0.0, 0.45 * size, round_);
    }
    let drops = lead - soft * log(sum);
    way /= sum;
    lean *= smoothstep(0.1, 0.6, u) / all;
    draw /= all;
    body /= sum;

    // What is in both, with a soft turn from one into the other.
    let blend = max(0.35 * size * wet, 1e-3);
    let h = clamp(0.5 + 0.5 * (edge - drops) / blend, 0.0, 1.0);
    let depth = mix(drops, edge, h) + blend * h * (1.0 - h);
    way = mix(way, edge_way, h);
    let rim = 0.16 * size;
    lean += side * h * wet * smoothstep(vec2<f32>(-rim), vec2<f32>(0.0), past - corner);

    // Exact at the outline, whatever the swaying did to lengths.
    let qx = dpdx(q) * scale;
    let qy = dpdy(q) * scale;
    let slant = vec2<f32>(dot(way, qx), dot(way, qy));
    let out = depth / clamp(length(slant), 0.3, 3.0);

    // The picture swirls in the liquid and draws up with its drop, which bends it at the rim.
    let on = swim(q + draw, SWIRL * wet * u, 3.0 + 4.0 * u);

    let slope = 1.3 * lean - ahead * 0.75 * crest * s;
    let lit = dot(normalize(vec3<f32>(slope, 1.0)), LIGHT) / LIGHT.z;
    let light = clamp(1.0 + SHADE * (lit - 1.0), 0.5, 1.15);

    let clear = max(out, 0.0);
    let drop_alpha = look.now.w * body * 0.35 * (0.62 * exp(-clear / 9.0) + 0.38 * exp(-clear / 34.0));

    var c = vec4<f32>(0.0);
    let there = clamp(0.5 - out * scale, 0.0, 1.0) * select(1.0, 0.0, u >= 1.0);
    let right = dpdx(on);
    let down = dpdy(on);
    if (there > 0.0) {
        let noise = fract(52.9829189 * fract(dot(pixel.xy, vec2<f32>(0.06711056, 0.00583715))));
        let loose = min(t / 0.03, 1.0);
        for (var i = 0; i < SAMPLES; i++) {
            let spot = (fract(vec2<f32>(0.7548777, 0.5698403) * f32(i + 1) + noise) - 0.5) * loose;
            let uv = (on + right * spot.x + down * spot.y) / (2.0 * half_) + 0.5;
            c += vec4<f32>(textureSampleLevel(picture, smooth_picture, uv, 0.0).rgb, 1.0);
        }
        c = vec4<f32>(min(c.rgb / f32(SAMPLES) * light, vec3<f32>(1.0)), 1.0) * there;
    }
    if (look.target_.x > 0.5 && c.a > 0.0) {
        let v = c.rgb / c.a;
        c = vec4<f32>(select(pow((v + 0.055) / 1.055, vec3<f32>(2.4)), v / 12.92, v <= vec3<f32>(0.04045)) * c.a, c.a);
    }
    c.a += drop_alpha * (1.0 - c.a);
    return c;
}
