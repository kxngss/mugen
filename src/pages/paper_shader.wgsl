// The board: desk, sheet, border and printed model, and the tide that carries one page's model
// into the next. Lengths are points, `s` device pixels per point. Colours blend in sRGB.
//
// Uniforms: two sides of six vec4 each (see `Look::pack`), the page being left and the one shown,
// then the tide.

struct Side {
    rect: vec4<f32>,
    fill: vec3<f32>,
    rule: vec3<f32>,
    edge: vec3<f32>,
    accent: vec3<f32>,
    model: i32,
    origin: vec2<f32>,
    cell: vec2<f32>,
    fade: vec2<f32>,
    weight: f32,
    finite: f32,
    anchor: vec2<f32>,
    margin: vec4<f32>,
};

fn unpack(v: f32) -> vec3<f32> {
    // Whole already. Adding a half would round white up to 2^24, which has no colour bits left.
    let n = u32(max(v, 0.0));
    return vec3<f32>(f32((n >> 16u) & 255u), f32((n >> 8u) & 255u), f32(n & 255u)) / 255.0;
}

fn side(at: u32) -> Side {
    let b = u_rune.params[at + 1u];
    let c = u_rune.params[at + 2u];
    let d = u_rune.params[at + 3u];
    let e = u_rune.params[at + 4u];
    var o: Side;
    o.rect = u_rune.params[at];
    o.fill = unpack(b.x);
    o.rule = unpack(b.y);
    o.edge = unpack(b.z);
    o.model = i32(b.w + 0.5);
    o.origin = c.xy;
    o.cell = max(c.zw, vec2<f32>(0.01));
    o.fade = d.xy;
    o.weight = d.z;
    o.finite = d.w;
    o.anchor = e.xy;
    o.accent = unpack(e.z);
    o.margin = u_rune.params[at + 5u];
    return o;
}

fn cover(d: f32, w: f32) -> f32 {
    return clamp(w * 0.5 - abs(d) + 0.5, 0.0, 1.0);
}

// The device pixel position a mark `w` pixels wide is sharpest at, near `c` points.
fn snap(c: f32, w: f32) -> f32 {
    let half = 0.5 * (round(w) - 2.0 * floor(round(w) * 0.5));
    return round(c * u_rune.scale - half) + half;
}

// One straight mark across `x` at `c`.
fn stroke_at(x: f32, c: f32, w: f32) -> f32 {
    return cover(x * u_rune.scale - snap(c, w), w);
}

// Marks across `x` every `every`. Odd ones are `fade` strong.
fn repeated(x: f32, o: f32, every: f32, fade: f32, w: f32) -> f32 {
    let n = round((x - o) / every);
    let odd = abs(n - 2.0 * round(n * 0.5));
    return stroke_at(x, o + n * every, w) * mix(1.0, fade, clamp(odd, 0.0, 1.0));
}

// How far `x` is from the lattice point next to it: 0 on it, 1 half way to the next.
fn reach(x: f32, o: f32, every: f32) -> f32 {
    return abs(fract((x - o) / every + 0.5) - 0.5) * 2.0;
}

// Lines grow out of their lattice points: how much of the mark shows `u` along, `g` grown.
fn grown(u: f32, g: f32) -> f32 {
    return clamp((g * 1.3 - u) / 0.3, 0.0, 1.0);
}

// Coverage of the model in its own colour, and in the accent.
fn marks(p: vec2<f32>, m: Side, g: f32) -> vec2<f32> {
    let s = u_rune.scale;
    let w = max(m.weight * s, 1.0);
    let q = p - m.origin;
    let c = m.cell;
    if (m.model == 0 || g <= 0.0) {
        return vec2<f32>(0.0);
    }
    if (m.model == 1) {
        let d = max(1.5 * m.weight * s, 1.0);
        let n = round(q / c);
        let at = m.origin + n * c;
        let centre = vec2<f32>(snap(at.x, d), snap(at.y, d));
        let odd = clamp(abs(n - 2.0 * round(n * 0.5)), vec2<f32>(0.0), vec2<f32>(1.0));
        let f = min(mix(1.0, m.fade.x, odd.x), mix(1.0, m.fade.y, odd.y));
        // A growing dot overshoots before it settles.
        let r = d * 0.5 * g * (1.0 + 1.6 * (1.0 - g));
        return vec2<f32>(clamp(r - length(p * s - centre) + 0.5, 0.0, 1.0) * f, 0.0);
    }
    if (m.model == 2) {
        let a = repeated(p.y, m.origin.y, c.y, m.fade.y, w);
        return vec2<f32>(a * grown(reach(p.x, m.origin.x, c.y * 2.0), g), 0.0);
    }
    if (m.model == 3) {
        let a = repeated(p.y, m.origin.y, c.y, m.fade.y, w) * grown(reach(p.x, m.origin.x, c.x), g);
        let b = repeated(p.x, m.origin.x, c.x, m.fade.x, w) * grown(reach(p.y, m.origin.y, c.y), g);
        return vec2<f32>(max(a, b), 0.0);
    }
    if (m.model == 4) {
        let big = c.x * 5.0;
        let ua = grown(reach(p.x, m.origin.x, big), g);
        let ub = grown(reach(p.y, m.origin.y, big), g);
        let fine = max(
            repeated(p.y, m.origin.y, c.x, 1.0, w) * ua,
            repeated(p.x, m.origin.x, c.x, 1.0, w) * ub,
        );
        let bold = max(
            repeated(p.y, m.origin.y, big, 1.0, w) * ua,
            repeated(p.x, m.origin.x, big, 1.0, w) * ub,
        );
        return vec2<f32>(max(fine * 0.42 * m.fade.x, bold * m.fade.y), 0.0);
    }
    if (m.model == 5) {
        let at = m.origin + round(q / c) * c;
        let arm = clamp(min(c.x, c.y) * 0.16, 2.0, 12.0) * g;
        let d = abs(p - at);
        let a = stroke_at(p.y, at.y, w) * clamp((arm - d.x) * s + 0.5, 0.0, 1.0);
        let b = stroke_at(p.x, at.x, w) * clamp((arm - d.y) * s + 0.5, 0.0, 1.0);
        return vec2<f32>(max(a, b) * m.fade.x, 0.0);
    }
    if (m.model == 6) {
        let gap = c.x * 0.8660254;
        let n = round(q.x / gap);
        let odd = abs(n - 2.0 * round(n * 0.5));
        let up = stroke_at(p.x, m.origin.x + n * gap, w)
            * grown(reach(p.y, m.origin.y + 0.5 * c.x * odd, c.x), g);
        let u = grown(reach(p.x, m.origin.x, gap), g);
        let a = q.y - q.x * 0.5773503;
        let b = q.y + q.x * 0.5773503;
        let da = (a - c.x * round(a / c.x)) * 0.8660254;
        let db = (b - c.x * round(b / c.x)) * 0.8660254;
        return vec2<f32>(max(up, max(cover(da * s, w), cover(db * s, w)) * u) * m.fade.x, 0.0);
    }
    if (m.model == 7) {
        let r = vec2<f32>(3.0, 1.7320508) * c.x;
        let a = q - r * round(q / r);
        let h = q - r * 0.5;
        let b = h - r * round(h / r);
        var v = abs(a);
        if (dot(b, b) < dot(a, a)) {
            v = abs(b);
        }
        let slant = v.x * 0.8660254 + v.y * 0.5;
        let d = c.x * 0.8660254 - max(v.y, slant);
        var off = v.x;
        if (slant > v.y) {
            off = v.y * 0.8660254 - v.x * 0.5;
        }
        let u = 1.0 - abs(off) / (c.x * 0.5);
        return vec2<f32>(cover(d * s, w) * grown(u, g) * m.fade.x, 0.0);
    }
    if (m.model == 8) {
        // Squares between the four-way corners, each split by a bar lying one way, then the other.
        let v = q / c.x;
        let i = floor(v);
        let odd = abs((i.x + i.y) - 2.0 * round((i.x + i.y) * 0.5));
        var f = abs(v - i - vec2<f32>(0.5));
        if (odd > 0.5) {
            f = f.yx;
        }
        let bar = 0.2742919;
        let along = vec2<f32>(0.5 - bar, 0.5);
        let t = clamp(dot(f - vec2<f32>(bar, 0.0), along) / dot(along, along), 0.0, 1.0);
        let arm = length(f - vec2<f32>(bar, 0.0) - along * t);
        let middle = length(vec2<f32>(max(f.x - bar, 0.0), f.y));
        let a = cover(arm * c.x * s, w) * grown(1.0 - t, g);
        let b = cover(middle * c.x * s, w) * grown(0.95, g);
        return vec2<f32>(max(a, b) * m.fade.x, 0.0);
    }
    if (m.model == 9 || m.model == 10) {
        // margin: line or cue column from the left, header from the top, footer from the bottom.
        let top = m.anchor.y + m.margin.y;
        let left = m.anchor.x + m.margin.x;
        let foot = m.margin.z;
        let below = clamp((p.y - top) * s, 0.0, 1.0);
        var rows = repeated(p.y, m.origin.y, c.y, m.fade.y, w)
            * grown(reach(p.x, m.origin.x, c.y * 2.0), g);
        rows = rows * mix(1.0, below, m.finite);
        let run = grown(reach(p.y, m.origin.y, c.y * 4.0), g);
        if (m.model == 9) {
            return vec2<f32>(rows, stroke_at(p.x, left, w) * run);
        }
        // Not `mix`: next to a number this large, `foot` would round to the nearest 64.
        let end = select(1e9, foot, m.finite > 0.5);
        let notes = step(p.y, end) * step(left, p.x);
        let cue = stroke_at(p.x, left, w) * step(p.y, end) * mix(1.0, below, m.finite);
        let across = max(stroke_at(p.y, top, w), stroke_at(p.y, end, w) * m.finite)
            * grown(reach(p.x, m.origin.x, c.y * 4.0), g);
        return vec2<f32>(rows * notes, max(cue * run, across));
    }
    if (m.model == 11) {
        let every = c.y * 3.0;
        let base = m.origin.y + floor((q.y + c.y * 0.5) / every) * every;
        let u = grown(reach(p.x, m.origin.x, c.y * 4.0), g);
        let dash = clamp((0.3 - abs(fract(q.x / (c.y * 0.8)) - 0.5)) * c.y * 0.8 * s, 0.0, 1.0);
        let head = stroke_at(p.y, base, w) * 0.6;
        let middle = stroke_at(p.y, base + c.y, w) * 0.6 * dash;
        let foot = stroke_at(p.y, base + c.y * 2.0, w);
        return vec2<f32>(max(head, middle) * u * m.fade.y, foot * u * m.fade.y);
    }
    if (m.model == 12) {
        let tall = c.y * 4.0;
        let every = tall + c.x;
        let n = floor((q.y + c.x * 0.5) / every);
        let base = m.origin.y + n * every;
        let j = clamp(round((p.y - base) / c.y), 0.0, 4.0);
        // On a sheet the staves keep to its margins and are closed at both ends.
        let l = m.rect.x + m.margin.x;
        let r = m.rect.x + m.rect.z - m.margin.x;
        let whole = step(m.rect.y + m.margin.y * 0.5, base)
            * step(base + tall, m.rect.y + m.rect.w - m.margin.y * 0.5);
        let inside = clamp((p.x - l) * s + 1.0, 0.0, 1.0) * clamp((r - p.x) * s + 1.0, 0.0, 1.0);
        let on = mix(1.0, inside * whole, m.finite);
        let lines = stroke_at(p.y, base + j * c.y, w) * grown(reach(p.x, m.origin.x, tall * 2.0), g);
        let bars = max(stroke_at(p.x, l, w), stroke_at(p.x, r, w)) * m.finite
            * step(base, p.y + 0.5) * step(p.y - 0.5, base + tall) * g;
        return vec2<f32>(max(lines, bars) * on * m.fade.y, 0.0);
    }
    if (m.model == 13) {
        let u = grown(reach(p.x, m.origin.x, c.y * 2.0), g);
        let rows = repeated(p.y, m.origin.y, c.y, m.fade.y, w) * u;
        // 55 degrees, as broad-nib italics lean. margin.w is where the slants cross the top.
        let v = p.x + p.y * 0.7002075 - m.margin.w;
        let d = (v - c.x * round(v / c.x)) * 0.8191520;
        let lean = cover(d * s, w) * grown(reach(p.y, m.origin.y, c.y), g) * 0.5;
        return vec2<f32>(max(rows, lean * m.fade.x), 0.0);
    }
    // Polar: rings and spokes about the anchor.
    let v = p - m.anchor;
    let r = length(v);
    let spoke = 0.2617994;
    let turn = atan2(v.y, v.x) / spoke;
    let ring = cover((r - c.x * round(r / c.x)) * s, w) * grown(reach(turn, 0.0, 1.0), g);
    let off = r * sin((turn - round(turn)) * spoke);
    let ray = cover(off * s, w) * grown(reach(r, 0.0, c.x), g) * clamp((r - c.x) * s, 0.0, 1.0);
    return vec2<f32>(max(ring * step(c.x * 0.5, r), ray) * m.fade.x, 0.0);
}

// A page's paper with its model on it. `wash` tints the marks as the tide passes.
fn printed(p: vec2<f32>, m: Side, g: f32, wash: vec4<f32>) -> vec3<f32> {
    let k = marks(p, m, g);
    var c = mix(m.fill, mix(m.rule, wash.rgb, wash.a), k.x);
    c = mix(c, mix(m.accent, wash.rgb, wash.a), k.y);
    return c;
}

fn box(p: vec2<f32>, r: vec4<f32>) -> f32 {
    let half = r.zw * 0.5;
    let d = abs(p - r.xy - half) - half;
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0);
}

fn smoother(t: f32) -> f32 {
    return t * t * t * (t * (6.0 * t - 15.0) + 10.0);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let s = u_rune.scale;
    let size = u_rune.size;
    let p = in.uv * size;
    let to = side(6u);
    let tide = u_rune.params[12];
    let desk = unpack(u_rune.params[13].x);
    let cool = unpack(u_rune.params[13].y);
    let warm = unpack(u_rune.params[13].z);
    let t = tide.x;

    var rect = to.rect;
    var finite = to.finite;
    var edge = to.edge;
    var page: vec3<f32>;
    if (tide.w < 0.5) {
        page = printed(p, to, 1.0, vec4<f32>(0.0));
    } else {
        let was = side(0u);
        // The sheet itself glides from one shape to the other.
        let e = smoother(t);
        rect = mix(was.rect, to.rect, e);
        finite = mix(was.finite, to.finite, e);
        edge = mix(was.edge, to.edge, e);

        // The crest runs across the window with a liquid edge. `behind` is how far past a point
        // it is, in points.
        let dir = tide.y;
        let wide = size.x * 0.34;
        var across = p.x;
        if (dir > 0.0) {
            across = size.x - p.x;
        }
        let y = p.y / max(size.y, 1.0);
        let swell = sin(y * 5.2 + t * 3.0) * 0.030 + sin(y * 11.7 - t * 4.1) * 0.012 + (y - 0.5) * 0.10;
        let head = mix(-wide * 0.75, size.x + wide * 0.75, t);
        let behind = head - across + swell * size.x;
        let k = clamp(behind / wide + 0.5, 0.0, 1.0);

        // The water lifts the paper: what lies under the crest is seen through a moving lens.
        let lift = exp(-pow(behind / (wide * 0.22), 2.0));
        let bend = -dir * lift * (behind / (wide * 0.22)) * 9.0 * tide.z;
        let seen = p + vec2<f32>(bend, bend * 0.25 * cos(y * 9.0 + t * 5.0));

        // The old model draws back into its lattice points, then the new one grows out of its own.
        // When only colours change the marks stay whole.
        let hold = u_rune.params[13].w;
        let back = max(hold, 1.0 - smoothstep(0.10, 0.50, k));
        let out = max(hold, smoothstep(0.50, 0.92, k));
        let glow = mix(cool, warm, clamp(y + 0.25 * sin(t * 4.0 + p.x * 0.004), 0.0, 1.0));
        let wash = vec4<f32>(glow, lift * 0.95 * tide.z);
        let old = printed(seen, was, back, wash);
        let new_page = printed(seen, to, out, wash);
        page = mix(old, new_page, smoothstep(-1.5, 1.5, behind));

        // The rim: one bright line, coloured at its edges, and contours trailing after it.
        let strength = tide.z * smoothstep(0.0, 0.12, t) * (1.0 - smoothstep(0.88, 1.0, t));
        let split = vec3<f32>(behind - 0.75, behind, behind + 0.75);
        let core = exp(-(split * split) / 2.6);
        let trail = exp(-max(behind, 0.0) / 46.0) * step(0.0, behind);
        let contour = pow(0.5 + 0.5 * cos(behind * 0.42), 10.0) * trail * 0.30;
        let sheen = exp(-abs(behind) / 70.0) * 0.13;
        let light = clamp(core * 0.95 + vec3<f32>(contour + sheen), vec3<f32>(0.0), vec3<f32>(1.0));
        page = mix(page, mix(glow, vec3<f32>(1.0), core.y * 0.6), light * strength);
    }

    // Desk, the sheet's shadow on it, the sheet, and its border just inside the edge.
    let corner = round(rect.xy * s) / s;
    let snapped = vec4<f32>(corner, round((rect.xy + rect.zw) * s) / s - corner);
    let d = box(p, snapped);
    let drop = box(p - vec2<f32>(0.0, 10.0), snapped);
    let shade = exp(-max(drop, 0.0) / 22.0) * 0.55 * finite;
    var c = desk * (1.0 - shade);
    c = mix(c, page, clamp(0.5 - d * s, 0.0, 1.0));
    let line = cover((d + 0.75) * s, 1.5 * s) * finite;
    c = mix(c, edge, line);
    return rune_from_srgb(vec4<f32>(c, 1.0));
}
