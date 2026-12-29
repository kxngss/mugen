//! Draws a page's paper on the GPU, and the tide that turns one page's paper into the next.
//!
//! The tide is a liquid crest that runs across the window in page order. Ahead of it the old
//! model draws back into the points it is built on; behind it the new one grows out of its own.

use crate::interface::theme::Theme;
use crate::pages::paper::{Model, Paper};
use rune::{Color, El, ElementShader, ShaderSpec, el};
use std::cell::OnceCell;

/// Closest dots and lines may come on screen before every other one fades away.
const MIN_DOTS: f64 = 7.0;
const MIN_LINES: f64 = 3.5;
/// How far past the window an endless page's edges lie while they glide in or out.
const BEYOND: f32 = 60.0;
/// Seconds a page's paper takes to change, and a setting's.
const PAGE_SECS: f64 = 0.85;
const SETTING_SECS: f64 = 0.6;

thread_local! {
    static SPEC: OnceCell<ShaderSpec> = const { OnceCell::new() };
}

pub fn spec() -> ShaderSpec {
    SPEC.with(|spec| {
        spec.get_or_init(|| ShaderSpec::new(include_str!("paper_shader.wgsl")))
            .clone()
    })
}

/// Paper as it sits on screen, in window points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The sheet: x, y, width, height. An endless page reaches past the window.
    pub rect: [f32; 4],
    finite: bool,
    fill: Color,
    rule: Color,
    accent: Color,
    edge: Color,
    model: Model,
    /// A lattice point, moved by whole periods to near the window's corner to keep `f32` exact.
    origin: [f32; 2],
    cell: [f32; 2],
    /// Strength of every other mark along each axis, or of the model as a whole.
    fade: [f32; 2],
    weight: f32,
    /// The corner margins count from, or the middle of a polar model.
    anchor: [f32; 2],
    margin: [f32; 4],
}

/// Doubles a spacing until it is no closer than `min`, and how strong the marks in between are.
fn octave(mut step: f64, min: f64) -> (f64, f32) {
    if !step.is_normal() || step <= 0.0 {
        return (min, 0.0);
    }
    while step < min {
        step *= 2.0;
    }
    (step, ((step - min) / min).clamp(0.0, 1.0) as f32)
}

/// How strongly marks `step` apart show: not at all below `from`, fully above `to`.
fn strength(step: f64, from: f64, to: f64) -> f32 {
    ((step - from) / (to - from)).clamp(0.0, 1.0) as f32
}

/// Where a model starts on its page, in page pixels.
pub struct Base {
    /// From the left and the top of the sheet.
    pub margin: [f64; 2],
    pub origin: [f64; 2],
    /// Where the summary of Cornell notes begins, from the top.
    pub foot: f64,
}

impl Base {
    pub fn new(paper: &Paper) -> Self {
        let mm = f64::from(paper.dpi) / 25.4;
        let sheet = paper.sheet();
        let corner = sheet.map_or([0.0; 2], |[l, t, ..]| [l, t]);
        let middle = sheet.map_or([0.0; 2], |_| paper.center);
        let [w, h] = paper.size;
        // Small sheets get smaller margins.
        let limit = |v: f64, share: f64, side: f64| match sheet {
            Some(_) => (v * mm).min(share * side),
            None => v * mm,
        };
        let b = paper.cell[1];
        let (margin, origin) = match paper.model {
            Model::Lines => ([0.0; 2], [middle[0], corner[1]]),
            Model::Notebook | Model::Cornell | Model::Handwriting | Model::Music => {
                let x = match paper.model {
                    Model::Notebook => limit(28.0, 0.16, w),
                    Model::Cornell => limit(60.0, 0.29, w),
                    _ => limit(14.0, 0.08, w),
                };
                let y = limit(26.0, 0.1, h);
                ([x, y], [corner[0], corner[1] + y])
            }
            Model::Calligraphy => ([0.0; 2], [middle[0], corner[1] + b]),
            _ => ([0.0; 2], middle),
        };
        // The summary starts on a line.
        let rows = ((0.8 * h - margin[1]) / b).round().max(0.0);
        Self {
            margin,
            origin,
            foot: margin[1] + rows * b,
        }
    }
}

impl Look {
    /// Without the line around a sheet, for where the sheet is all there is.
    pub fn bare(self) -> Self {
        Self {
            edge: self.fill,
            ..self
        }
    }

    pub fn new(paper: &Paper, theme: &Theme, camera: ([f64; 2], f64), window: (f32, f32)) -> Self {
        let (at, zoom) = camera;
        let screen = |world: [f64; 2]| [0, 1].map(|i| at[i] + world[i] * zoom);
        let sheet = paper.sheet();
        let corner = sheet.map_or([0.0; 2], |[l, t, ..]| [l, t]);
        let middle = sheet.map_or([0.0; 2], |_| paper.center);
        let [w, h] = paper.size;
        let [a, b] = paper.cell;
        let Base {
            margin,
            origin,
            foot,
        } = Base::new(paper);
        let origin = screen(origin);

        let [x, y] = [a * zoom, b * zoom];
        let (cell, fade) = match paper.model {
            Model::Dots => {
                let (x, y) = (octave(x, MIN_DOTS), octave(y, MIN_DOTS));
                ([x.0, y.0], [x.1, y.1])
            }
            Model::Grid => {
                let (x, y) = (octave(x, MIN_LINES), octave(y, MIN_LINES));
                ([x.0, y.0], [x.1, y.1])
            }
            Model::Lines | Model::Notebook | Model::Cornell => {
                let y = octave(y, MIN_LINES);
                ([x, y.0], [1.0, y.1])
            }
            Model::Calligraphy => {
                let y = octave(y, MIN_LINES);
                ([x, y.0], [strength(x, 3.0, 8.0), y.1])
            }
            Model::Graph => (
                [x, x],
                [strength(x, 2.5, 6.0), strength(5.0 * x, 4.0, 10.0)],
            ),
            Model::Handwriting => ([x, y], [1.0, strength(y, 2.0, 5.0)]),
            Model::Music => ([x, y], [1.0, strength(y, 1.0, 3.5)]),
            _ => ([x, y], [strength(x.min(y), 3.0, 8.0); 2]),
        };
        let [x, y] = cell;
        // What the model repeats after, growing out of its lattice points included.
        let period = match paper.model {
            Model::Lines | Model::Notebook | Model::Cornell => [4.0 * y, 4.0 * y],
            Model::Graph => [5.0 * x, 5.0 * x],
            Model::Isometric => [x * 3f64.sqrt(), x],
            Model::Hexagons => [3.0 * x, x * 3f64.sqrt()],
            Model::Pentagons => [2.0 * x, 2.0 * x],
            Model::Handwriting => [4.0 * y, 3.0 * y],
            Model::Music => [8.0 * y, 4.0 * y + x],
            Model::Calligraphy => [2.0 * y, 2.0 * y],
            _ => [2.0 * x, 2.0 * y],
        };
        let lean = (origin[0] + origin[1] * 0.700_207_5).rem_euclid(x.max(1e-3));

        let top = screen(corner);
        Self {
            rect: match sheet {
                Some(_) => [top[0], top[1], w * zoom, h * zoom].map(|v| v as f32),
                None => [
                    -BEYOND,
                    -BEYOND,
                    window.0 + 2.0 * BEYOND,
                    window.1 + 2.0 * BEYOND,
                ],
            },
            finite: sheet.is_some(),
            fill: paper.fill(theme),
            rule: paper.rule(theme),
            accent: paper.accent(theme),
            edge: paper.edge(theme),
            model: paper.model,
            origin: [0, 1].map(|i| origin[i].rem_euclid(period[i].max(1e-3)) as f32),
            cell: cell.map(|v| v as f32),
            fade,
            weight: (paper.weight * zoom.clamp(0.6, 4.0)) as f32,
            anchor: match paper.model {
                Model::Polar => screen(middle),
                _ => top,
            }
            .map(|v| v as f32),
            margin: [
                margin[0] * zoom,
                margin[1] * zoom,
                top[1] + foot * zoom,
                lean,
            ]
            .map(|v| v as f32),
        }
    }

    /// The same paper with its marks `cell` points apart, as an endless swatch.
    pub fn swatch(paper: &Paper, theme: &Theme, cell: [f64; 2], size: (f32, f32)) -> Self {
        let paper = Paper {
            infinite: true,
            dpi: 96,
            cell,
            weight: 1.0,
            ..*paper
        };
        let middle = [size.0, size.1].map(|v| f64::from(v) / 2.0);
        let at = match paper.model {
            Model::Lines | Model::Grid | Model::Graph => middle.map(|v| v + cell[1] / 2.0),
            Model::Notebook | Model::Cornell => [0.0, 0.0],
            _ => middle,
        };
        let mut look = Self::new(&paper, theme, (at, 1.0), size);
        (look.cell, look.fade) = (cell.map(|v| v as f32), [1.0; 2]);
        // Margins are for whole pages. A swatch shows them at its own scale.
        match paper.model {
            Model::Notebook => look.margin[0] = size.0 * 0.26,
            Model::Cornell => (look.margin[0], look.margin[1]) = (size.0 * 0.34, size.1 * 0.2),
            Model::Music => look.origin[1] = (size.1 - 4.0 * cell[1] as f32) / 2.0,
            Model::Handwriting => look.origin[1] = (size.1 - 2.0 * cell[1] as f32) / 2.0,
            _ => {}
        }
        look
    }

    fn pack(&self) -> [[f32; 4]; 6] {
        let ([x, y], [a, b], [f, g], [u, v]) = (self.origin, self.cell, self.fade, self.anchor);
        [
            self.rect,
            [
                packed(self.fill),
                packed(self.rule),
                packed(self.edge),
                self.model as u8 as f32,
            ],
            [x, y, a, b],
            [f, g, self.weight, f32::from(u8::from(self.finite))],
            [u, v, packed(self.accent), 0.0],
            self.margin,
        ]
    }
}

/// A colour's sRGB bytes as one number, which `f32` holds exactly.
pub fn packed(color: Color) -> f32 {
    u32::from_str_radix(&color.hex()[1..7], 16).unwrap_or(0) as f32
}

/// One look on its way into another.
pub struct Tide {
    from: Look,
    /// 1 runs right to left, as going to the next page does; -1 left to right.
    pub dir: f32,
    /// How far the water bends and lights the paper.
    force: f32,
    /// Only colours change, so the marks stay whole.
    hold: bool,
    secs: f64,
    /// Clock at the first step.
    start: Option<f64>,
    t: f32,
}

impl Tide {
    pub fn page(from: Look, dir: f32) -> Self {
        Self {
            from,
            dir,
            force: 1.0,
            hold: false,
            secs: PAGE_SECS,
            start: None,
            t: 0.0,
        }
    }

    /// For a changed setting: quicker and calmer, setting off from the panel.
    pub fn setting(from: Look, hold: bool) -> Self {
        Self {
            force: 0.6,
            hold,
            secs: SETTING_SECS,
            ..Self::page(from, -1.0)
        }
    }

    /// Whether nothing of it has shown yet.
    pub fn waiting(&self) -> bool {
        self.start.is_none()
    }

    /// Moves to `clock` and returns whether there is still way to go.
    pub fn step(&mut self, clock: f64) -> bool {
        let secs = self.secs / crate::interface::motion::rate();
        let t = ((clock - *self.start.get_or_insert(clock)) / secs).clamp(0.0, 1.0) as f32;
        // Sets off and lands gently, and keeps moving in between.
        self.t = 0.45 * t + 0.55 * t * t * (3.0 - 2.0 * t);
        t < 1.0
    }

    /// The look that fills most of the window now, for a change that interrupts this one.
    pub fn showing(&self, to: Look) -> Look {
        if self.t < 0.5 { self.from } else { to }
    }

    /// Where the sheet is on its way to `to`.
    pub fn rect(&self, to: &Look) -> [f32; 4] {
        let t = self.t;
        if t >= 1.0 {
            return to.rect;
        }
        let e = t * t * t * (t * (6.0 * t - 15.0) + 10.0);
        [0, 1, 2, 3].map(|i| self.from.rect[i] + (to.rect[i] - self.from.rect[i]) * e)
    }
}

/// Paper across the whole parent.
pub fn view(look: &Look, tide: Option<&Tide>, theme: &Theme) -> El {
    let colors = [
        packed(theme.desk),
        packed(theme.rim_cool),
        packed(theme.violet),
        f32::from(u8::from(tide.is_some_and(|tide| tide.hold))),
    ];
    let motion = tide.map_or([0.0; 4], |tide| [tide.t, tide.dir, tide.force, 1.0]);
    let from = tide.map_or(look, |tide| &tide.from);
    let shader = from
        .pack()
        .into_iter()
        .chain(look.pack())
        .chain([motion, colors])
        .fold(ElementShader::new(spec()), ElementShader::uniform_vec4);
    el().absolute(0.0, 0.0)
        .w_full()
        .h_full()
        // Shows until the shader is ready.
        .fill(if look.finite { theme.desk } else { look.fill })
        .shader(shader)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: (f32, f32) = (800.0, 600.0);

    #[test]
    fn marks_thin_out_instead_of_crowding_when_zoomed_out() {
        assert_eq!(octave(24.0, 10.0), (24.0, 1.0));
        let (step, fade) = octave(15.0, 10.0);
        assert!(step == 15.0 && fade == 0.5);
        assert_eq!(octave(9.0, 10.0).0, 18.0);
        assert_eq!(octave(0.0, 10.0), (10.0, 0.0));
        assert_eq!(octave(f64::NAN, 10.0), (10.0, 0.0));
    }

    #[test]
    fn far_from_the_start_marks_still_land_on_their_pixel() {
        let theme = Theme::default();
        for model in Model::ALL {
            let paper = Paper {
                model,
                ..Paper::default()
            };
            let near = Look::new(&paper, &theme, ([12.0, 12.0], 1.0), WINDOW);
            let far = Look::new(&paper, &theme, ([12.0 - 24.0e6, 12.0], 1.0), WINDOW);
            assert!(near.origin.iter().chain(&far.origin).all(|v| v.is_finite()));
            assert!(far.origin[0].abs() < 1000.0, "{model:?}");
            if matches!(model, Model::Dots | Model::Grid | Model::Lines) {
                assert!((near.origin[0] - far.origin[0]).abs() < 0.01, "{model:?}");
            }
        }
    }

    #[test]
    fn the_sheet_glides_from_one_shape_to_the_next() {
        let theme = Theme::default();
        let endless = Paper::default();
        let sheet = Paper {
            infinite: false,
            ..endless
        };
        let camera = ([400.0, 300.0], 0.4);
        let [from, to] = [endless, sheet].map(|p| Look::new(&p, &theme, camera, WINDOW));
        let mut tide = Tide::page(from, 1.0);
        assert!(tide.step(5.0));
        assert_eq!(tide.rect(&to), from.rect);
        assert!(tide.step(5.0 + PAGE_SECS / 2.0));
        let mid = tide.rect(&to);
        assert!(from.rect[0] < mid[0] && mid[0] < to.rect[0], "{mid:?}");
        assert!(!tide.step(5.0 + PAGE_SECS));
        assert_eq!(tide.rect(&to), to.rect);
        assert_eq!(tide.showing(to), to);
    }

    #[test]
    fn a_colour_survives_being_packed() {
        assert_eq!(packed(Color::srgb(0xf5efe0)), 0xf5efe0 as f32);
        assert_eq!(packed(Color::srgb(0xffffff)), 0xffffff as f32);
    }
}
