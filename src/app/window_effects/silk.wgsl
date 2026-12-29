// The window as a cloth that is pulled through one place. Every pixel asks which bit of the cloth is
// over it: the pull tells how far along, the narrowing how far around. Lengths are points, and
// places are counted from where the cloth goes through. The constants are in `silk.rs`.

struct Look {
    // The window's middle on the layer, and half its size.
    window: vec4<f32>,
    // Where the cloth goes through, from the window's middle; the way to that middle; how much of a
    // stream it becomes, below zero if down is against the clock.
    through: vec4<f32>,
    // The way to the farthest corner, seconds, pixels in a point, and whether there is a shadow.
    now: vec4<f32>,
    // Whether the target takes linear light.
    target_: vec4<f32>,
};

@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smooth_picture: sampler;

const PI: f32 = 3.14159265;
const SAMPLES: i32 = 12;

struct Bit {
    // Its place on the window, from the window's middle.
    at: vec2<f32>,
    // How far outside the cloth it is, on the screen: exact at the hem, and good enough far from it.
    out: f32,
    apart: f32,
    light: f32,
};

@vertex
fn lay_vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

fn facing(angle: f32) -> vec2<f32> {
    return vec2<f32>(cos(angle), sin(angle));
}

// How much of the cloth has gone through.
fn pulled(t: f32) -> f32 {
    return look.now.x * pow(clamp(t / SECONDS, 0.0, 1.0), PULL);
}

// How far `p` is outside the flat window, and which way is out.
fn beyond(p: vec2<f32>) -> vec3<f32> {
    let past = abs(p) - look.window.zw;
    let side = select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
    if (past.x > 0.0 && past.y > 0.0) {
        let far = length(past);
        return vec3<f32>(far, past / far * side);
    }
    if (past.x > past.y) {
        return vec3<f32>(past.x, side.x, 0.0);
    }
    return vec3<f32>(past.y, 0.0, side.y);
}

fn cloth(p: vec2<f32>, t: f32) -> Bit {
    let reach = look.now.x;
    let away = max(length(p), 1e-3);
    let far = min(away / reach, 1.0);
    let gone = pulled(t) / reach;
    let stream = smoothstep(0.0, 0.7, gone) * look.through.w;

    // Around: the sides come together into a stream, the more the closer to where it goes through,
    // and nothing tears, whatever is behind that place. This is Kepler's equation.
    var around = atan2(p.y, p.x) - look.through.z - SWAY * stream * far;
    around -= 2.0 * PI * round(around / (2.0 * PI));
    let tight = NARROW * abs(stream) * mix(1.0, 0.72, far);
    var on = around + 0.85 * tight * sign(around);
    for (var i = 0; i < 4; i++) {
        on -= (on - tight * sin(on) - around) / (1.0 - tight * cos(on));
    }
    let spread = 1.0 - tight * cos(on);

    // Along: what lies here has come this far, the far end a little later.
    let come = pulled(t - LAG * far);
    // Cloth that is wider than the room it has lies in folds.
    let room = min(away * spread / (away + come), 1.0);
    let full = sqrt(max(1.0 / (room * room) - 1.0, 0.0));
    let steep = STEEP * full / (full + 1.1);
    let wave = FOLDS * on + 1.5 * sin(2.0 * on + 0.6) + 0.9 * sin(5.0 * on + 2.0) + 1.7 * far * sin(2.0 * on + 4.5 * far);
    let fine = 0.30 * smoothstep(0.75, 0.15, room);
    let up = (sin(wave) + fine * sin(2.0 * wave + 1.0)) / (1.0 + fine);
    let slope = steep * (cos(wave) + 2.0 * fine * cos(2.0 * wave + 1.0)) / (1.0 + 2.0 * fine);
    // Seen a little from the side, so its folds bend what is on it and its hem.
    let height = steep * away * spread / FOLDS * up;
    let along = max(away + come + 0.8 * height, 0.0);

    let heading = facing(look.through.z + on);
    let across = vec2<f32>(-heading.y, heading.x);
    var bit: Bit;
    // Before the pull it is the window to the last pixel, which angles are too coarse for.
    bit.at = look.through.xy + select(p, heading * along, t > 0.0);
    let edge = beyond(bit.at);
    let slant = vec2<f32>(dot(edge.yz, heading), dot(edge.yz, across));
    bit.out = edge.x / max(length(slant / vec2<f32>(1.0, room)), 1e-3);
    bit.apart = max(bit.out, edge.x / length(slant / vec2<f32>(1.0, max(room, 0.4))));

    // It dips where it goes through.
    let here = p / away;
    let dip = 0.9 * min(come / 60.0, 1.0) * exp(-away / 70.0);
    let lean = vec2<f32>(-here.y, here.x) * slope + here * dip;
    let lit = dot(normalize(vec3<f32>(-lean, 1.0)), LIGHT) / LIGHT.z;
    let hollow = 0.20 * steep / STEEP * (0.5 - 0.5 * up) + 0.35 * dip;
    bit.light = clamp(1.0 + SHADE * (lit - 1.0), 0.25, 1.08) * (1.0 - hollow);
    return bit;
}

@fragment
fn silk_fs(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let t = look.now.y;
    let scale = look.now.z;
    let p = pixel.xy / scale - look.window.xy - look.through.xy;
    let gone = pulled(t);
    // The cloth now and as the shutter opened. In between, and within the pixel, it is as good as
    // straight, which spares working it out for every sample.
    let near = cloth(p, t);
    let before = cloth(p, max(t - SHUTTER, 0.0));
    let right = dpdx(near.at);
    let down = dpdy(near.at);
    let blur = pulled(t) - pulled(t - SHUTTER);
    // The shadow is as wide as around the window, and goes with the last of the cloth.
    let out = max(near.apart, 0.0);
    let left = 1.0 - exp(-(look.now.x - gone) / 260.0);
    let drop_alpha = look.now.w * left * 0.35 * (0.62 * exp(-out / 9.0) + 0.38 * exp(-out / 34.0));

    var c = vec4<f32>(0.0);
    if (near.out < 2.0 * blur + 40.0) {
        // Moments and places within the pixel are mixed together, in another order in each pixel.
        let noise = fract(52.9829189 * fract(dot(pixel.xy, vec2<f32>(0.06711056, 0.00583715))));
        let loose = min(gone / 6.0, 1.0);
        for (var i = 0; i < SAMPLES; i++) {
            let n = f32(i);
            let ago = (n + noise) / f32(SAMPLES);
            let spot = (fract(vec2<f32>(0.7548777, 0.5698403) * (n + 1.0) + noise) - 0.5) * loose;
            let there = clamp(0.5 - mix(near.out, before.out, ago) * scale, 0.0, 1.0);
            let bit = mix(near.at, before.at, ago) + right * spot.x + down * spot.y;
            let uv = bit / (2.0 * look.window.zw) + 0.5;
            let ui = textureSampleLevel(picture, smooth_picture, uv, 0.0).rgb;
            c += vec4<f32>(min(ui * mix(near.light, before.light, ago), vec3<f32>(1.0)), 1.0) * there;
        }
        c /= f32(SAMPLES);
    }
    if (look.target_.x > 0.5 && c.a > 0.0) {
        let s = c.rgb / c.a;
        c = vec4<f32>(select(pow((s + 0.055) / 1.055, vec3<f32>(2.4)), s / 12.92, s <= vec3<f32>(0.04045)) * c.a, c.a);
    }
    c.a += drop_alpha * (1.0 - c.a);
    return c;
}
