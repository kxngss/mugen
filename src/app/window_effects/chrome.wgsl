// Living metal. It runs through the points of the sign as a tube, bristles like a magnetic fluid,
// and becomes a slab that is the window. Lengths are points; inside the metal one is half the
// window's width, counted from the window's middle. The numbers come from `chrome.rs`.

struct Look {
    // The window's middle on the layer, and half its size.
    window: vec4<f32>,
    // The layer's size, pixels in a point, and how much of everything there is.
    layer: vec4<f32>,
    // Seconds it has been swaying, how far the spikes are out, how flat it is pressed, and how much
    // of the window shows in it.
    now: vec4<f32>,
    // How far the window alone is there, whether there are a shadow and a picture of the desktop,
    // and whether the target takes linear light.
    last: vec4<f32>,
    // Where the tube runs, and how thick it is there.
    at: array<vec4<f32>, COUNT>,
};

@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smooth_picture: sampler;
@group(0) @binding(3) var desk: texture_2d<f32>;

const STUDIO: vec3<f32> = vec3<f32>(0.02, 0.025, 0.03);

@vertex
fn lay_vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

fn tube(p: vec3<f32>) -> f32 {
    var far = 1e3;
    for (var i = 0; i < COUNT - 1; i++) {
        let a = look.at[i];
        let b = look.at[i + 1];
        if (a.w <= 0.0 && b.w <= 0.0) {
            continue;
        }
        let pa = p - a.xyz;
        let ba = b.xyz - a.xyz;
        let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-5), 0.0, 1.0);
        let one = length(pa - ba * h) - mix(a.w, b.w, h);
        let m = max(0.03 - abs(far - one), 0.0) / 0.03;
        far = min(far, one) - m * m * 0.0075;
    }
    return far;
}

// Whether the tube, its spikes and its ripples can be seen at `q` at all. Most of the layer is
// spared the way through the metal by this.
fn near_tube(q: vec2<f32>) -> bool {
    let more = 0.03 + 0.11 * look.now.y;
    for (var i = 0; i < COUNT - 1; i++) {
        let a = look.at[i];
        let b = look.at[i + 1];
        let thick = max(a.w, b.w);
        if (thick <= 0.0) {
            continue;
        }
        let pa = q - a.xy;
        let ba = b.xy - a.xy;
        let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-5), 0.0, 1.0);
        if (length(pa - ba * h) < thick + more) {
            return true;
        }
    }
    return false;
}

fn metal_at(p: vec3<f32>) -> f32 {
    let t = look.now.x;
    let press = look.now.z;
    var slab = 1e3;
    var metal = 1e3;
    if (press < 1.0) {
        metal = tube(p);
        if (metal < 0.2) {
            let s = sin(p * 34.0 + vec3<f32>(0.0, t * 5.0, t * 3.0));
            let thorn = pow(clamp(0.5 + 0.5 * s.x * s.y + 0.25 * s.z, 0.0, 1.0), 3.0);
            metal -= thorn * look.now.y * 0.11
                + 0.006 * sin(p.x * 11.0 + t * 9.0) * sin(p.y * 13.0 - t * 7.0) * (1.0 - press);
        }
    }
    if (press > 0.0) {
        let b = abs(p) - vec3<f32>(1.0, look.window.w / look.window.z, 0.03) + 0.02;
        slab = length(max(b, vec3<f32>(0.0))) + min(max(b.x, max(b.y, b.z)), 0.0) - 0.02;
    }
    if (press <= 0.0) {
        return metal;
    }
    if (press >= 1.0) {
        return slab;
    }
    return mix(metal, slab, press);
}

// What the metal sees: the desktop, bent, in a dark studio with two long lamps.
fn around(r: vec3<f32>, p: vec2<f32>) -> vec3<f32> {
    var c = STUDIO;
    if (look.last.z > 0.5) {
        var q = (p + r.xy * look.window.z * 0.9) / look.layer.xy;
        q = 1.0 - abs(1.0 - (q - 2.0 * floor(q / 2.0)));
        c = textureSampleLevel(desk, smooth_picture, q, 0.0).rgb * 1.15;
    }
    let lamp = smoothstep(0.0, 1.0, 1.0 - abs(r.y + 0.55 + 0.12 * sin(r.x * 3.0)) / 0.10)
        + 0.7 * smoothstep(0.0, 1.0, 1.0 - abs(r.y - 0.3 + 0.1 * r.x) / 0.05);
    c = mix(c * 0.55, vec3<f32>(1.0), clamp(lamp, 0.0, 1.0) * 0.95);
    return mix(c, STUDIO, 0.75 * smoothstep(0.35, 0.95, r.y));
}

fn page(p: vec2<f32>) -> vec3<f32> {
    let uv = (p - look.window.xy) / (2.0 * look.window.zw) + 0.5;
    return textureSampleLevel(picture, smooth_picture, uv, 0.0).rgb;
}

// How far `p` is outside the window.
fn box(p: vec2<f32>) -> f32 {
    let q = abs(p - look.window.xy) - look.window.zw;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
}

@fragment
fn chrome_fs(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let scale = look.layer.z;
    let p = pixel.xy / scale;
    let press = look.now.z;
    let last = look.last.x;
    let wide = 2.0 * look.window.z;
    let q = (p - look.window.xy) / look.window.z;
    let dot_ = 1.0 / (look.window.z * scale);
    let tall = look.window.w / look.window.z;
    let edge = box(p);

    // The slab's shadow becomes the one the other ways of closing give the window.
    let below = max(box(p - vec2<f32>(0.0, wide * 0.02)), 0.0);
    let out = max(edge, 0.0);
    let drop_alpha = look.last.y * mix(
        0.5 * press * exp(-below / (wide * 0.035)),
        0.35 * (0.62 * exp(-out / 9.0) + 0.38 * exp(-out / 34.0)),
        last,
    );

    var c = vec4<f32>(0.0);
    let on_slab = press > 0.0 && all(abs(q) < vec2<f32>(1.02, tall + 0.02));
    if (last < 1.0 && (on_slab || near_tube(q))) {
        var at = vec3<f32>(q, 0.5);
        var best = at;
        var near = 1e3;
        for (var i = 0; i < 56; i++) {
            let s = metal_at(at);
            if (s < near) {
                near = s;
                best = at;
            }
            if (s < 0.0015 || at.z < -0.5) {
                break;
            }
            at.z -= max(s * 0.62, 0.0015);
        }
        let cover = 1.0 - smoothstep(0.0015, 0.0015 + dot_ * 1.5, near);
        if (cover > 0.0) {
            let h = vec2<f32>(0.0025, -0.0025);
            let n = normalize(
                h.xyy * metal_at(best + h.xyy) + h.yyx * metal_at(best + h.yyx)
                    + h.yxy * metal_at(best + h.yxy) + h.xxx * metal_at(best + h.xxx),
            );
            let r = reflect(vec3<f32>(0.0, 0.0, -1.0), n);
            let rim = pow(1.0 - clamp(n.z, 0.0, 1.0), 3.0);
            let spot = pow(max(0.0, dot(r, normalize(vec3<f32>(-0.4, -0.6, 0.7)))), 60.0);
            var metal = around(r, p) + rim * 0.35 + spot * 0.9;
            // Oil on the metal, a breath of it.
            metal *= 1.0 + 0.10 * cos(6.28 * (n.z * 1.3 + vec3<f32>(0.0, 0.33, 0.67)));
            let shown = mix(metal, page(p), look.now.w * smoothstep(0.55, 0.98, n.z));
            c = vec4<f32>(clamp(shown, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0) * cover;
        }
    }
    if (last > 0.0) {
        c = mix(c, vec4<f32>(page(p), 1.0) * clamp(0.5 - edge * scale, 0.0, 1.0), last);
    }
    if (look.last.w > 0.5 && c.a > 0.0) {
        let v = c.rgb / c.a;
        c = vec4<f32>(select(pow((v + 0.055) / 1.055, vec3<f32>(2.4)), v / 12.92, v <= vec3<f32>(0.04045)) * c.a, c.a);
    }
    c.a += drop_alpha * (1.0 - c.a);
    return c * look.layer.w;
}
