//! The chart kinds, drawn from the cells: names in the first row and column, numbers in between.

use super::cells::{Format, number};
use super::{
    AlignX, AlignY, DataBody, Drawing, Form, Legend, Mark, Palette, Stack, Words, over, shorten,
    text, wide,
};
use crate::interface::theme::{CHART_DARK, CHART_LIGHT};
use rune::Color;
use std::f64::consts::{FRAC_PI_2, TAU};

/// Room around everything.
pub const INSET: f64 = 14.0;
/// Between fills that touch.
const APART: f64 = 2.0;
pub const SWATCH: f64 = 10.0;

/// What the cells say.
struct Numbers {
    /// Names of the columns of numbers, and of the rows.
    series: Vec<String>,
    rows: Vec<String>,
    /// By series, then by row.
    values: Vec<Vec<Option<f64>>>,
    /// Colours given to a series or row by hand.
    series_back: Vec<Option<u32>>,
    row_back: Vec<Option<u32>>,
}

fn numbers(body: &DataBody) -> Numbers {
    let [rows, cols] = body.size();
    let look = &body.look;
    let (top, left) = (
        usize::from(look.header_row && rows > 1),
        usize::from(look.header_col && cols > 1),
    );
    let words = |r: usize, c: usize| body.cells[r][c].words.trim().to_owned();
    Numbers {
        series: (left..cols)
            .map(|c| {
                let name = (top > 0).then(|| words(0, c)).filter(|w| !w.is_empty());
                name.unwrap_or_else(|| tr!("object.data.chart.series_name", name = c - left + 1))
            })
            .collect(),
        rows: (top..rows)
            .map(|r| {
                if left > 0 {
                    words(r, 0)
                } else {
                    (r - top + 1).to_string()
                }
            })
            .collect(),
        values: (left..cols)
            .map(|c| {
                let value = |r: usize| number(&body.cells[r][c].words);
                (top..rows).map(value).collect()
            })
            .collect(),
        series_back: (left..cols)
            .map(|c| (top > 0).then(|| body.cells[0][c].back).flatten())
            .collect(),
        row_back: (top..rows)
            .map(|r| (left > 0).then(|| body.cells[r][0].back).flatten())
            .collect(),
    }
}

/// Values along an axis, and where its lines are.
#[derive(Clone, Debug, PartialEq)]
pub struct Scale {
    pub low: f64,
    pub high: f64,
    pub ticks: Vec<f64>,
}

impl Scale {
    /// A round step that makes about so many parts of a length.
    pub fn step(length: f64, parts: f64) -> f64 {
        let rough = length / parts;
        let ten = 10_f64.powf(rough.log10().floor());
        [1.0, 2.0, 2.5, 5.0, 10.0]
            .map(|v| v * ten)
            .into_iter()
            .find(|step| *step >= rough * 0.999)
            .unwrap_or(ten * 10.0)
    }

    /// About so many even steps around `low..high`, unless an end is given.
    pub fn new(low: f64, high: f64, ends: [Option<f64>; 2], parts: f64) -> Self {
        let (mut low, mut high) = (ends[0].unwrap_or(low), ends[1].unwrap_or(high));
        if high <= low {
            // One value, or ends the wrong way around.
            let by = low.abs().max(1.0) * 0.5;
            (low, high) = match ends {
                [_, Some(high)] => (high - by, high),
                [Some(low), None] => (low, low + by),
                _ => (low - by, low + by),
            };
        }
        let step = Self::step(high - low, parts);
        if ends[0].is_none() {
            low = (low / step + 1e-9).floor() * step;
        }
        if ends[1].is_none() {
            high = (high / step - 1e-9).ceil() * step;
        }
        let first = (low / step - 1e-9).ceil() as i64;
        let ticks = (0..60)
            .map(|i| (first + i) as f64 * step)
            .take_while(|v| *v <= high + step * 1e-6)
            .collect();
        Self { low, high, ticks }
    }

    fn share(&self, value: f64) -> f64 {
        ((value - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
    }
}

struct Painter<'a> {
    body: &'a DataBody,
    data: Numbers,
    ink: Color,
    label: text::Look,
    colors: Vec<Color>,
    all: Drawing,
}

pub fn draw(body: &DataBody, size: [f64; 2], ink: Color) -> Drawing {
    let label = body.label();
    let data = numbers(body);
    let mut p = Painter {
        colors: Vec::new(),
        all: Drawing::default(),
        body,
        data,
        ink,
        label,
    };
    let round = matches!(body.look.form, Form::Pie | Form::Donut);
    p.colors = p.colors(round);
    let mut area = [INSET, INSET, size[0] - INSET, size[1] - INSET];
    if let Some(mut title) = body.title(area[2] - area[0], ink) {
        title.rect[0] += INSET;
        title.rect[1] += INSET;
        area[1] += title.rect[3] + 10.0;
        p.all.words.push(title);
    }
    p.legend(&mut area, round);
    if area[2] - area[0] < 8.0 || area[3] - area[1] < 8.0 {
        return p.all;
    }
    match body.look.form {
        Form::Pie | Form::Donut => p.pie(area),
        Form::Radar => p.radar(area),
        Form::Scatter => p.scatter(area),
        _ => p.along(area),
    }
    p.all
}

/// A colour for each of some things that show in `ink`, unless it was given one.
pub fn colors(look: &super::Look, given: &[Option<u32>], ink: Color) -> Vec<Color> {
    let dark = ink.luminance() > 0.35;
    let count = given.len();
    let away = if dark { Color::BLACK } else { Color::WHITE };
    // Steps of one colour, each lighter than the last on paper and darker on slate.
    let step = |color: Color, i: usize| {
        color.mix(
            away,
            0.72 * i as f32 / count.saturating_sub(1).max(1) as f32,
        )
    };
    given
        .iter()
        .enumerate()
        .map(|(i, given)| {
            if let Some(rgb) = given {
                return Color::srgb(*rgb);
            }
            // Past the last colour everything is grey: a repeated one would mislead.
            let rest = ink.alpha(0.4);
            match look.palette {
                Palette::Mixed => {
                    let all = if dark { CHART_DARK } else { CHART_LIGHT };
                    all.get(i).map_or(rest, |&rgb| Color::srgb(rgb))
                }
                Palette::Single => step(look.hue.map_or(ink, Color::srgb), i),
                Palette::Greys => step(ink.mix(away, 0.12), i),
                Palette::Own => match look.own.get(i) {
                    Some(own) => own.map_or(ink, Color::srgb),
                    None => rest,
                },
            }
        })
        .collect()
}

impl Painter<'_> {
    /// A colour for each series, or for each slice.
    fn colors(&self, round: bool) -> Vec<Color> {
        let given = if round {
            &self.data.row_back
        } else {
            &self.data.series_back
        };
        colors(&self.body.look, given, self.ink)
    }

    fn format(&self) -> Format<'_> {
        let look = &self.body.look;
        Format {
            places: match look.places as usize {
                0 => None,
                n => Some(n - 1),
            },
            short: look.short,
            before: &look.before,
            after: &look.after,
        }
    }

    /// Height of a line of words beside the marks.
    fn line(&self) -> f64 {
        self.label.size * 1.25
    }

    /// Words on one line in a box, held at `x` across and at the middle down.
    fn say(&mut self, words: String, rect: [f64; 4], x: AlignX, y: AlignY, ink: Color) {
        let look = text::Look {
            align: x,
            down: y,
            ..self.label.clone()
        };
        self.all.words.push(Words {
            words,
            rect,
            look,
            ink,
        });
    }

    /// Words with their middle at a point.
    fn say_at(&mut self, words: String, [x, y]: [f64; 2], ink: Color) {
        let (w, h) = (wide(&words, &self.label) + 2.0, self.line());
        let rect = [x - w / 2.0, y - h / 2.0, w, h];
        self.say(words, rect, AlignX::Center, AlignY::Middle, ink);
    }

    fn legend(&mut self, area: &mut [f64; 4], round: bool) {
        let names = if round {
            &self.data.rows
        } else {
            &self.data.series
        }
        .clone();
        let place = match self.body.look.legend {
            Legend::None => return,
            Legend::Auto if names.len() < 2 => return,
            Legend::Auto if round => Legend::Right,
            Legend::Auto => Legend::Top,
            place => place,
        };
        let [l, t, r, b] = *area;
        let (line, gap) = (self.line(), 16.0);
        let across = r - l;
        let most = if place == Legend::Right {
            across * 0.4
        } else {
            across
        };
        let names: Vec<(String, f64)> = names
            .iter()
            .map(|name| {
                let name = shorten(name, &self.label, (most - SWATCH - 6.0).max(1.0));
                let width = SWATCH + 6.0 + wide(&name, &self.label);
                (name, width)
            })
            .collect();
        // Rows of entries as wide as there is room, or one under the other.
        let mut rows: Vec<Vec<(usize, f64)>> = vec![Vec::new()];
        let mut x = 0.0;
        for (i, (_, width)) in names.iter().enumerate() {
            let full = place == Legend::Right || x + width > across;
            if full && !rows.last().is_some_and(Vec::is_empty) {
                rows.push(Vec::new());
                x = 0.0;
            }
            if let Some(row) = rows.last_mut() {
                row.push((i, x));
            }
            x += width + gap;
        }
        let step = line + 4.0;
        let tall = rows.len() as f64 * step;
        // It never takes more than half of the chart.
        if place != Legend::Right && tall > (b - t) / 2.0 {
            return;
        }
        let widest = names.iter().map(|(_, w)| *w).fold(0.0, f64::max);
        let (left, top) = match place {
            Legend::Right => {
                area[2] -= widest + gap;
                (r - widest, t + ((b - t - tall) / 2.0).max(0.0))
            }
            Legend::Bottom => {
                area[3] -= tall + 8.0;
                (l, b - tall + 4.0)
            }
            _ => {
                area[1] += tall + 8.0;
                (l, t)
            }
        };
        for (i, row) in rows.iter().enumerate() {
            let y = top + i as f64 * step;
            if y + line > b + 1.0 {
                break;
            }
            for &(entry, x) in row {
                let (name, width) = &names[entry];
                let swatch = [left + x, y + (line - SWATCH) / 2.0, SWATCH, SWATCH];
                let color = self.colors[entry];
                self.all.marks.push(Mark::Bar(swatch, [3.0; 4], color));
                let rect = [left + x + SWATCH + 6.0, y, width - SWATCH - 6.0, line];
                self.say(name.clone(), rect, AlignX::Left, AlignY::Middle, self.ink);
            }
        }
    }

    /// The lowest and highest value there is, with nothing at all as 0 to 1.
    fn range(&self) -> [f64; 2] {
        let look = &self.body.look;
        let rows = self.data.rows.len();
        let stacks = matches!(look.form, Form::Columns | Form::Bars | Form::Area);
        let mut all: Vec<f64> = if stacks && look.stack == Stack::Full {
            vec![0.0, 100.0]
        } else if stacks && look.stack == Stack::Stacked {
            (0..rows)
                .flat_map(|row| {
                    let of = |sign: f64| {
                        let values = self.data.values.iter().filter_map(|s| s[row]);
                        values.filter(|v| v * sign > 0.0).sum::<f64>()
                    };
                    [of(1.0), of(-1.0)]
                })
                .collect()
        } else {
            self.data
                .values
                .iter()
                .flatten()
                .flatten()
                .copied()
                .collect()
        };
        // The length of a bar means nothing unless it starts at zero.
        if all.is_empty() || look.zero || stacks {
            all.push(0.0);
        }
        let low = all.iter().copied().fold(f64::INFINITY, f64::min);
        let high = all.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if low == high && low == 0.0 {
            return [0.0, 1.0];
        }
        [low, high]
    }

    fn scale(&self) -> Scale {
        let look = &self.body.look;
        let [low, high] = self.range();
        Scale::new(low, high, [number(&look.min), number(&look.max)], 5.0)
    }

    fn percent(&self) -> bool {
        let look = &self.body.look;
        look.stack == Stack::Full && matches!(look.form, Form::Columns | Form::Bars | Form::Area)
    }

    /// The names of an axis's lines.
    fn ticks(&self, scale: &Scale) -> Vec<String> {
        let mut format = self.format();
        if self.percent() {
            (format.before, format.after) = ("", "%");
        }
        scale.ticks.iter().map(|v| format.write(*v)).collect()
    }

    /// Titles of the axes: that of the upright one stands over it, so it reads without turning.
    fn axis_titles(&mut self, [l, t, r, b]: &mut [f64; 4]) {
        let look = &self.body.look;
        let (x, y) = (look.title_x.trim(), look.title_y.trim());
        let (x, y) = (
            shorten(x, &self.label, *r - *l),
            shorten(y, &self.label, *r - *l),
        );
        let (line, quiet) = (self.line(), self.ink.alpha(0.7));
        if !y.is_empty() {
            let rect = [*l, *t, *r - *l, line];
            self.say(y, rect, AlignX::Left, AlignY::Middle, quiet);
            *t += line + 8.0;
        }
        if !x.is_empty() {
            let rect = [*l, *b - line, *r - *l, line];
            self.say(x, rect, AlignX::Center, AlignY::Middle, quiet);
            *b -= line + 6.0;
        }
    }

    /// Lines of the scale across the plot, and its names beside or under it.
    fn rule(&mut self, scale: &Scale, [l, t, r, b]: [f64; 4], upright: bool, base: bool) {
        let look = &self.body.look;
        let (grid, named) = (look.grid, look.scale);
        let names = self.ticks(scale);
        let line = self.line();
        for (&value, name) in scale.ticks.iter().zip(names) {
            let share = scale.share(value);
            let ends = if upright {
                let y = b - share * (b - t);
                [[l, y], [r, y]]
            } else {
                let x = l + share * (r - l);
                [[x, t], [x, b]]
            };
            let zero = base && value == 0.0;
            if grid || zero {
                let color = self.ink.alpha(if zero { 0.42 } else { 0.13 });
                self.all.marks.push(Mark::Line(ends.to_vec(), 1.0, color));
            }
            if named {
                let quiet = self.ink.alpha(0.7);
                if upright {
                    let rect = [l - 208.0, ends[0][1] - line / 2.0, 200.0, line];
                    self.say(name, rect, AlignX::Right, AlignY::Middle, quiet);
                } else {
                    self.say_at(name, [ends[0][0], b + 6.0 + line / 2.0], quiet);
                }
            }
        }
    }

    /// Room for the names of a scale at the left, and half a line so the topmost has some.
    fn margin(&self, scale: &Scale, area: &mut [f64; 4]) {
        if self.body.look.scale {
            let names = self.ticks(scale);
            let widest = names
                .iter()
                .map(|n| wide(n, &self.label))
                .fold(0.0, f64::max);
            area[0] += (widest + 8.0).min((area[2] - area[0]) * 0.5);
            area[1] += self.line() / 2.0;
        }
    }

    /// Columns, bars, lines and areas: rows of numbers one after another along an axis.
    fn along(&mut self, mut area: [f64; 4]) {
        let look = self.body.look.clone();
        let scale = self.scale();
        let lying = look.form == Form::Bars;
        let bars = matches!(look.form, Form::Columns | Form::Bars);
        let count = self.data.rows.len().max(1);
        let line = self.line();
        self.axis_titles(&mut area);
        let mut names = self.data.rows.clone();
        if lying {
            let most = (area[2] - area[0]) * 0.35;
            for name in &mut names {
                *name = shorten(name, &self.label, most);
            }
            if look.names {
                let widest = names
                    .iter()
                    .map(|n| wide(n, &self.label))
                    .fold(0.0, f64::max);
                area[0] += widest + 8.0;
            }
            if look.scale {
                area[3] -= line + 6.0;
                area[2] -= wide(self.ticks(&scale).last().map_or("", |w| w), &self.label) / 2.0;
            }
        } else {
            self.margin(&scale, &mut area);
            if look.names {
                area[3] -= line + 6.0;
            }
        }
        if look.values && !lying {
            area[1] += line * 0.6;
        }
        let [l, t, r, b] = area;
        if r - l < 4.0 || b - t < 4.0 {
            return;
        }
        self.rule(&scale, area, !lying, true);

        let slot = if lying { b - t } else { r - l } / count as f64;
        // Lines reach from side to side, bars stand in the middle of their share.
        let middle = |i: usize| match look.form {
            Form::Line | Form::Area if count > 1 => {
                let room = (r - l) * (1.0 - 1.0 / count as f64);
                (r - l - room) / 2.0 + i as f64 * room / (count - 1) as f64
            }
            _ => (i as f64 + 0.5) * slot,
        };
        let place = |along: f64, value: f64| {
            let share = scale.share(value);
            if lying {
                [l + share * (r - l), t + along]
            } else {
                [l + along, b - share * (b - t)]
            }
        };
        if look.names {
            let widest = names
                .iter()
                .map(|n| wide(n, &self.label))
                .fold(0.0, f64::max);
            let need = if lying { line } else { widest + 8.0 };
            // Names that would run into each other: every second, third and so on.
            let every = (need / slot).ceil().max(1.0) as usize;
            for (i, name) in names.into_iter().enumerate().step_by(every) {
                let quiet = self.ink.alpha(0.85);
                if lying {
                    let rect = [l - 408.0, t + middle(i) - line / 2.0, 400.0, line];
                    self.say(name, rect, AlignX::Right, AlignY::Middle, quiet);
                } else {
                    let name = shorten(&name, &self.label, slot * every as f64);
                    self.say_at(name, [l + middle(i), b + 6.0 + line / 2.0], quiet);
                }
            }
        }
        if bars {
            self.bars(slot, &scale, middle, place);
        } else {
            self.strokes(&scale, middle, place);
        }
    }

    /// Where each series starts and ends in a stack, by series and row.
    fn stacked(&self) -> Vec<Vec<Option<[f64; 2]>>> {
        let full = self.percent();
        let rows = self.data.rows.len();
        let mut ends = vec![[0.0; 2]; rows];
        let sums: Vec<f64> = (0..rows)
            .map(|row| {
                let values = self.data.values.iter().filter_map(|s| s[row]);
                values.map(f64::abs).sum()
            })
            .collect();
        self.data
            .values
            .iter()
            .map(|series| {
                (0..rows)
                    .map(|row| {
                        let value = series[row]?;
                        let value = if !full {
                            value
                        } else if sums[row] > 0.0 {
                            value.abs() / sums[row] * 100.0
                        } else {
                            0.0
                        };
                        let end = &mut ends[row][usize::from(value < 0.0)];
                        let from = *end;
                        *end += value;
                        Some([from, *end])
                    })
                    .collect()
            })
            .collect()
    }

    fn bars(
        &mut self,
        slot: f64,
        scale: &Scale,
        middle: impl Fn(usize) -> f64,
        place: impl Fn(f64, f64) -> [f64; 2],
    ) {
        let look = self.body.look.clone();
        let lying = look.form == Form::Bars;
        let beside = look.stack == Stack::Beside;
        let lanes = if beside { self.data.values.len() } else { 1 };
        let room = slot * 0.84 - APART * (lanes - 1) as f64;
        let thick = look.bar.min(room / lanes as f64).max(0.5);
        let step = thick + APART.min(slot * 0.84 / lanes as f64 * 0.2);
        let spans = if beside {
            let from = 0.0_f64.clamp(scale.low, scale.high);
            let span = |v: &Option<f64>| v.map(|v| [from, v]);
            let series = self.data.values.iter();
            series.map(|s| s.iter().map(span).collect()).collect()
        } else {
            self.stacked()
        };
        for row in 0..self.data.rows.len() {
            for (s, series) in spans.iter().enumerate() {
                let Some([from, to]) = series[row].filter(|[a, b]| a != b) else {
                    continue;
                };
                let lane = if beside { s } else { 0 };
                let along = middle(row) + (lane as f64 - (lanes - 1) as f64 / 2.0) * step;
                let down = to < from;
                // The last of a stack has the round end.
                let last = beside
                    || spans[s + 1..]
                        .iter()
                        .all(|next| next[row].is_none_or(|[a, b]| a == b || (b < a) != down));
                let (a, b) = (place(along, from), place(along, to));
                let i = usize::from(!lying);
                let length = (a[i] - b[i]).abs();
                let gap = if beside || from == 0.0 {
                    0.0
                } else {
                    APART.min(length / 2.0)
                };
                let length = length - gap;
                let low = a[i].min(b[i])
                    + if (b[i] < a[i]) || gap == 0.0 {
                        0.0
                    } else {
                        gap
                    };
                let radius = if last {
                    look.bar_radius.min(thick / 2.0).min(length)
                } else {
                    0.0
                };
                let (rect, corners) = if lying {
                    let end = if down {
                        [radius, 0.0, 0.0, radius]
                    } else {
                        [0.0, radius, radius, 0.0]
                    };
                    ([low, a[1] - thick / 2.0, length, thick], end)
                } else {
                    let end = if down {
                        [0.0, 0.0, radius, radius]
                    } else {
                        [radius, radius, 0.0, 0.0]
                    };
                    ([a[0] - thick / 2.0, low, thick, length], end)
                };
                let color = self.colors[s];
                self.all.marks.push(Mark::Bar(rect, corners, color));
                if !look.values {
                    continue;
                }
                let words = match self.data.values[s][row] {
                    Some(_) if self.percent() => format!("{:.0}%", to - from),
                    Some(value) => self.format().write(value),
                    None => continue,
                };
                let line = self.line();
                let width = wide(&words, &self.label);
                if beside {
                    let sign = if down { -1.0 } else { 1.0 };
                    let at = if lying {
                        [b[0] + sign * (width / 2.0 + 5.0), b[1]]
                    } else {
                        [b[0], b[1] - sign * (line / 2.0 + 2.0)]
                    };
                    self.say_at(words, at, self.ink);
                } else {
                    let need = if lying { width } else { line };
                    let across = if lying { line } else { width };
                    if length >= need && thick >= across * 0.8 {
                        let at = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
                        self.say_at(words, at, over(color, self.ink));
                    }
                }
            }
        }
    }

    /// Lines, with or without the area under them.
    fn strokes(
        &mut self,
        scale: &Scale,
        middle: impl Fn(usize) -> f64,
        place: impl Fn(f64, f64) -> [f64; 2],
    ) {
        let look = self.body.look.clone();
        let area = look.form == Form::Area;
        let floor = 0.0_f64.clamp(scale.low, scale.high);
        let spans: Vec<Vec<Option<[f64; 2]>>> = if area && look.stack != Stack::Beside {
            self.stacked()
        } else {
            let span = |v: &Option<f64>| v.map(|v| [floor, v]);
            let series = self.data.values.iter();
            series.map(|s| s.iter().map(span).collect()).collect()
        };
        let mut tops = Vec::new();
        for (s, series) in spans.iter().enumerate() {
            let color = self.colors[s];
            // A missing number is a gap, not a zero.
            for run in runs(series) {
                let line = |end: usize| {
                    let points: Vec<[f64; 2]> = run
                        .iter()
                        .map(|&(i, span)| place(middle(i), span[end]))
                        .collect();
                    if look.smooth { curve(&points) } else { points }
                };
                let top = line(1);
                if area && top.len() > 1 {
                    let foot = line(0);
                    let color = color.alpha(color.a * (look.shade / 100.0) as f32);
                    // In strips: neighbours share an edge, however the two lines cross.
                    for i in 1..top.len() {
                        let strip = vec![top[i - 1], top[i], foot[i], foot[i - 1]];
                        self.all.marks.push(Mark::Area(strip, color));
                    }
                }
                if top.len() > 1 && look.stroke > 0.0 {
                    tops.push(Mark::Line(top, look.stroke, color));
                }
                for &(i, [_, to]) in &run {
                    let at = place(middle(i), to);
                    if look.markers || run.len() == 1 {
                        tops.push(Mark::Dot(at, (look.marker / 2.0).max(1.0), color));
                    }
                    if look.values
                        && let Some(value) = self.data.values[s][i]
                    {
                        let words = self.format().write(value);
                        let up = self.line() / 2.0 + look.marker / 2.0 + 2.0;
                        self.say_at(words, [at[0], at[1] - up], self.ink);
                    }
                }
            }
        }
        self.all.marks.extend(tops);
    }

    /// Dots by two numbers. Without numbers in the first column they are counted.
    fn scatter(&mut self, mut area: [f64; 4]) {
        let look = self.body.look.clone();
        let scale = self.scale();
        let read: Vec<Option<f64>> = self.data.rows.iter().map(|w| number(w)).collect();
        let xs: Vec<Option<f64>> = if read.iter().any(Option::is_some) {
            read
        } else {
            (1..=read.len()).map(|i| Some(i as f64)).collect()
        };
        let all = || xs.iter().flatten().copied();
        let (low, high) = (
            all().fold(f64::INFINITY, f64::min),
            all().fold(f64::NEG_INFINITY, f64::max),
        );
        if low > high {
            return;
        }
        let across = Scale::new(low, high, [None; 2], 5.0);
        let line = self.line();
        self.axis_titles(&mut area);
        self.margin(&scale, &mut area);
        if look.names {
            area[3] -= line + 6.0;
        }
        area[2] -= 12.0;
        let [l, t, r, b] = area;
        if r - l < 4.0 || b - t < 4.0 {
            return;
        }
        self.rule(&scale, area, true, true);
        for &value in &across.ticks {
            let x = l + across.share(value) * (r - l);
            if look.grid {
                let color = self.ink.alpha(0.13);
                let ends = vec![[x, t], [x, b]];
                self.all.marks.push(Mark::Line(ends, 1.0, color));
            }
            if look.names {
                let words = Format {
                    before: "",
                    after: "",
                    places: None,
                    short: look.short,
                }
                .write(value);
                self.say_at(words, [x, b + 6.0 + line / 2.0], self.ink.alpha(0.85));
            }
        }
        let radius = (look.marker / 2.0).max(2.0);
        for s in 0..self.data.values.len() {
            for (i, x) in xs.iter().enumerate() {
                let (Some(x), Some(y)) = (x, self.data.values[s][i]) else {
                    continue;
                };
                // A dot past a given end is left out, not moved.
                if y < scale.low || y > scale.high {
                    continue;
                }
                let at = [l + across.share(*x) * (r - l), b - scale.share(y) * (b - t)];
                self.all.marks.push(Mark::Dot(at, radius, self.colors[s]));
                if look.values {
                    let words = self.format().write(y);
                    self.say_at(words, [at[0], at[1] - radius - line / 2.0 - 1.0], self.ink);
                }
            }
        }
    }

    /// Slices of the first series.
    fn pie(&mut self, [l, t, r, b]: [f64; 4]) {
        let look = self.body.look.clone();
        let values: Vec<f64> = self.data.values.first().map_or(Vec::new(), |series| {
            series.iter().map(|v| v.unwrap_or(0.0).max(0.0)).collect()
        });
        let sum: f64 = values.iter().sum();
        if sum <= 0.0 {
            return;
        }
        let words: Vec<String> = values
            .iter()
            .map(|v| match (look.percent, look.values) {
                (true, true) => format!("{} ({:.0}%)", self.format().write(*v), v / sum * 100.0),
                (true, false) => format!("{:.0}%", v / sum * 100.0),
                _ => self.format().write(*v),
            })
            .collect();
        let labels = look.values || look.percent;
        let widest = if labels {
            words
                .iter()
                .map(|w| wide(w, &self.label))
                .fold(0.0, f64::max)
        } else {
            0.0
        };
        let line = self.line();
        let (w, h) = (r - l, b - t);
        let radius = if labels {
            (w / 2.0 - widest - 8.0).min(h / 2.0 - line - 4.0)
        } else {
            w.min(h) / 2.0
        }
        .max(w.min(h) * 0.2);
        let middle = [(l + r) / 2.0, (t + b) / 2.0];
        let hole = if look.form == Form::Donut {
            radius * look.hole / 100.0
        } else {
            0.0
        };
        let shown = values.iter().filter(|v| **v > 0.0).count();
        let mut angle = look.start.to_radians() - FRAC_PI_2;
        for (i, value) in values.iter().enumerate().filter(|(_, v)| **v > 0.0) {
            let turn = value / sum * TAU;
            let gap = if shown > 1 { APART } else { 0.0 };
            let slice = slice(middle, [hole, radius], [angle, angle + turn], gap);
            self.all
                .marks
                .extend(slice.into_iter().map(|p| Mark::Area(p, self.colors[i])));
            if labels && value / sum > 0.015 {
                let (sin, cos) = (angle + turn / 2.0).sin_cos();
                let half = wide(&words[i], &self.label) / 2.0;
                let at = [
                    middle[0] + cos * (radius + 6.0 + half),
                    middle[1] + sin * (radius + 4.0 + line / 2.0),
                ];
                self.say_at(words[i].clone(), at, self.ink);
            }
            angle += turn;
        }
    }

    fn radar(&mut self, [l, t, r, b]: [f64; 4]) {
        let look = self.body.look.clone();
        let count = self.data.rows.len();
        if count < 3 {
            return;
        }
        let scale = self.scale();
        let line = self.line();
        let names: Vec<String> = if look.names {
            let names = self.data.rows.iter();
            names
                .map(|n| shorten(n, &self.label, (r - l) * 0.24))
                .collect()
        } else {
            Vec::new()
        };
        let widest = names
            .iter()
            .map(|n| wide(n, &self.label))
            .fold(0.0, f64::max);
        let radius = if look.names {
            ((r - l) / 2.0 - widest - 8.0).min((b - t) / 2.0 - line - 4.0)
        } else {
            (r - l).min(b - t) / 2.0
        };
        let middle = [(l + r) / 2.0, (t + b) / 2.0];
        if radius < 4.0 {
            return;
        }
        let at = |i: usize, share: f64| {
            let (sin, cos) = (i as f64 / count as f64 * TAU - FRAC_PI_2).sin_cos();
            [
                middle[0] + cos * radius * share,
                middle[1] + sin * radius * share,
            ]
        };
        let quiet = self.ink.alpha(0.13);
        if look.grid {
            for &value in &scale.ticks {
                let ring: Vec<_> = (0..=count)
                    .map(|i| at(i % count, scale.share(value)))
                    .collect();
                self.all.marks.push(Mark::Line(ring, 1.0, quiet));
            }
            for i in 0..count {
                let spoke = vec![middle, at(i, 1.0)];
                self.all.marks.push(Mark::Line(spoke, 1.0, quiet));
            }
        }
        for (i, name) in names.into_iter().enumerate() {
            let (sin, cos) = (i as f64 / count as f64 * TAU - FRAC_PI_2).sin_cos();
            let half = wide(&name, &self.label) / 2.0;
            let p = [
                middle[0] + cos * (radius + 7.0 + half),
                middle[1] + sin * (radius + 5.0 + line / 2.0),
            ];
            self.say_at(name, p, self.ink.alpha(0.85));
        }
        for s in 0..self.data.values.len() {
            let color = self.colors[s];
            // Its corners need a number each. A missing one is the middle.
            let mut points: Vec<[f64; 2]> = (0..count)
                .map(|i| at(i, self.data.values[s][i].map_or(0.0, |v| scale.share(v))))
                .collect();
            let shade = color.alpha(color.a * (look.shade / 100.0) as f32);
            for i in 0..count {
                let piece = vec![middle, points[i], points[(i + 1) % count]];
                self.all.marks.push(Mark::Area(piece, shade));
            }
            if look.markers {
                let radius = (look.marker / 2.0).max(1.0);
                let dots = points.iter().map(|&p| Mark::Dot(p, radius, color));
                self.all.marks.extend(dots);
            }
            points.push(points[0]);
            self.all
                .marks
                .push(Mark::Line(points, look.stroke.max(0.5), color));
        }
        if look.scale {
            let names = self.ticks(&scale);
            for (&value, name) in scale.ticks.iter().zip(names).skip(1) {
                let [x, y] = at(0, scale.share(value));
                let rect = [x + 5.0, y - line / 2.0, 200.0, line];
                self.say(
                    name,
                    rect,
                    AlignX::Left,
                    AlignY::Middle,
                    self.ink.alpha(0.55),
                );
            }
        }
    }
}

/// The stretches of a series without a gap, each value with its row.
fn runs(series: &[Option<[f64; 2]>]) -> Vec<Vec<(usize, [f64; 2])>> {
    let mut all = vec![Vec::new()];
    for (i, span) in series.iter().enumerate() {
        match (span, all.last_mut()) {
            (Some(span), Some(run)) => run.push((i, *span)),
            (None, Some(run)) if !run.is_empty() => all.push(Vec::new()),
            _ => {}
        }
    }
    all.retain(|run| !run.is_empty());
    all
}

/// A line through points that never swings past them, for points from left to right.
fn curve(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    const STEPS: usize = 14;
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let rise: Vec<f64> = points
        .windows(2)
        .map(|p| (p[1][1] - p[0][1]) / (p[1][0] - p[0][0]).max(1e-9))
        .collect();
    let lean: Vec<f64> = (0..n)
        .map(|i| match i {
            0 => rise[0],
            i if i == n - 1 => rise[n - 2],
            // Flat at a peak, and gentle beside a steep part.
            i if rise[i - 1] * rise[i] <= 0.0 => 0.0,
            i => 2.0 * rise[i - 1] * rise[i] / (rise[i - 1] + rise[i]),
        })
        .collect();
    let mut all = vec![points[0]];
    for i in 1..n {
        let (a, b) = (points[i - 1], points[i]);
        let w = b[0] - a[0];
        for k in 1..=STEPS {
            let u = k as f64 / STEPS as f64;
            let (u2, u3) = (u * u, u * u * u);
            let y = (2.0 * u3 - 3.0 * u2 + 1.0) * a[1]
                + (u3 - 2.0 * u2 + u) * w * lean[i - 1]
                + (3.0 * u2 - 2.0 * u3) * b[1]
                + (u3 - u2) * w * lean[i];
            all.push([a[0] + w * u, y]);
        }
    }
    all
}

/// A piece of a ring or pie, with half of `gap` left free along both of its sides. Pieces of
/// more than a third of a turn come in parts, as each has to be a simple outline.
fn slice(
    middle: [f64; 2],
    [inner, outer]: [f64; 2],
    [from, to]: [f64; 2],
    gap: f64,
) -> Vec<Vec<[f64; 2]>> {
    let point = |radius: f64, angle: f64| {
        let (sin, cos) = angle.sin_cos();
        [middle[0] + cos * radius, middle[1] + sin * radius]
    };
    // The same distance from the side is a wider angle further in.
    let trim = |radius: f64| {
        let trim = (gap / 2.0 / radius.max(1e-9)).min(1.0).asin();
        trim.min((to - from) / 2.0)
    };
    // The sides of a slice of a pie meet away from its middle.
    let tip = gap / 2.0 / ((to - from) / 2.0).sin().abs().max(0.05);
    let near = if inner > 0.0 { inner } else { tip.min(outer) };
    let ends = |radius: f64| {
        let by = trim(radius);
        [from + by, to - by]
    };
    let ([a0, a1], [b0, b1]) = (ends(outer), ends(near));
    let parts = ((to - from) / (TAU / 3.0)).ceil().max(1.0) as usize;
    let steps = ((to - from) / parts as f64 / 0.05).ceil().max(1.0) as usize;
    (0..parts)
        .map(|part| {
            let along = |k: usize| (part as f64 + k as f64 / steps as f64) / parts as f64;
            let far = (0..=steps).map(|k| point(outer, a0 + (a1 - a0) * along(k)));
            let back = (0..=steps).rev();
            let close = back.map(|k| point(near, b0 + (b1 - b0) * along(k)));
            far.chain(close).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::{Look, cells::tabbed};
    use super::*;

    fn chart(form: Form, words: &str, change: impl FnOnce(&mut Look)) -> Drawing {
        let mut look = Look {
            form,
            legend: Legend::None,
            ..Look::default()
        };
        change(&mut look);
        let mut body = DataBody::new(look);
        body.put(tabbed(words).unwrap());
        draw(&body, [400.0, 300.0], Color::BLACK)
    }

    fn bars(all: &Drawing) -> Vec<[f64; 4]> {
        let bar = |m: &Mark| match m {
            Mark::Bar(rect, ..) => Some(*rect),
            _ => None,
        };
        all.marks.iter().filter_map(bar).collect()
    }

    #[test]
    fn scales_step_by_round_numbers_and_hold_every_value() {
        for (low, high, want) in [
            (0.0, 24.0, (0.0, 25.0, 6)),
            (0.0, 97.0, (0.0, 100.0, 6)),
            (-3.0, 7.0, (-4.0, 8.0, 7)),
            (0.0, 0.7, (0.0, 0.8, 5)),
        ] {
            let scale = Scale::new(low, high, [None; 2], 5.0);
            let got = (scale.low, scale.high, scale.ticks.len());
            assert!((got.0 - want.0).abs() < 1e-9 && (got.1 - want.1).abs() < 1e-9);
            assert_eq!(got.2, want.2, "{scale:?}");
        }
        let given = Scale::new(0.0, 24.0, [Some(5.0), Some(30.0)], 5.0);
        assert_eq!((given.low, given.high), (5.0, 30.0));
        for odd in [
            Scale::new(3.0, 3.0, [None; 2], 5.0),
            Scale::new(0.0, 1.0, [Some(9.0), Some(2.0)], 5.0),
        ] {
            assert!(odd.high > odd.low && !odd.ticks.is_empty(), "{odd:?}");
        }
    }

    #[test]
    fn columns_are_as_high_as_their_numbers_and_stand_on_zero() {
        let all = chart(Form::Columns, "\tA\nx\t10\ny\t5\nz\t-5", |_| {});
        let bars = bars(&all);
        assert_eq!(bars.len(), 3);
        assert!((bars[0][3] - 2.0 * bars[1][3]).abs() < 1e-6);
        assert!((bars[1][3] - bars[2][3]).abs() < 1e-6);
        let foot = bars[0][1] + bars[0][3];
        assert!((bars[1][1] + bars[1][3] - foot).abs() < 1e-6);
        assert!((bars[2][1] - foot).abs() < 1e-6, "it hangs from zero");
        assert!(bars.iter().all(|bar| bar[2] <= 24.0));
        // Bars lie the other way.
        let lying = chart(Form::Bars, "\tA\nx\t10\ny\t5", |_| {});
        let lying = self::bars(&lying);
        assert!((lying[0][2] - 2.0 * lying[1][2]).abs() < 1e-6);
        assert!(lying[1][1] > lying[0][1], "the first is on top");
    }

    #[test]
    fn a_full_stack_reaches_the_same_height_everywhere() {
        let words = "\tA\tB\nx\t10\t30\ny\t1\t1";
        let all = chart(Form::Columns, words, |look| look.stack = Stack::Full);
        let bars = bars(&all);
        assert_eq!(bars.len(), 4);
        assert!((bars[1][1] - bars[3][1]).abs() < 1e-6);
        assert!((bars[0][1] - APART - bars[1][1] - bars[1][3]).abs() < 1e-6);
    }

    #[test]
    fn a_missing_number_is_a_gap_in_the_line() {
        let lines = |words: &str| {
            let all = chart(Form::Line, words, |look| {
                (look.grid, look.markers) = (false, false);
                look.zero = false;
            });
            let line = |m: &&Mark| matches!(m, Mark::Line(..));
            all.marks.iter().filter(line).count()
        };
        assert_eq!(lines("\tA\na\t1\nb\t2\nc\t3\nd\t4"), 1);
        assert_eq!(lines("\tA\na\t1\nb\t2\nc\t\nd\t4\ne\t5"), 2);
    }

    #[test]
    fn a_smooth_line_never_swings_past_its_points() {
        let points = [[0.0, 0.0], [10.0, 50.0], [20.0, 50.0], [30.0, 10.0]];
        let line = curve(&points);
        assert!(line.iter().all(|p| (0.0..=50.0 + 1e-9).contains(&p[1])));
        for p in points {
            let near = |q: &[f64; 2]| (q[0] - p[0]).abs() + (q[1] - p[1]).abs() < 1e-6;
            assert!(line.iter().any(near), "through {p:?}");
        }
    }

    #[test]
    fn slices_share_the_circle_by_their_numbers() {
        let all = chart(Form::Pie, "\tA\nx\t3\ny\t1\nz\t0", |_| {});
        let area = |points: &[[f64; 2]]| {
            let n = points.len();
            let cross = |i: usize| {
                let (a, b) = (points[i], points[(i + 1) % n]);
                a[0] * b[1] - b[0] * a[1]
            };
            ((0..n).map(cross).sum::<f64>() / 2.0).abs()
        };
        let mut by_color: Vec<(Color, f64)> = Vec::new();
        for mark in &all.marks {
            let Mark::Area(points, color) = mark else {
                continue;
            };
            match by_color.iter_mut().find(|(c, _)| c == color) {
                Some((_, sum)) => *sum += area(points),
                None => by_color.push((*color, area(points))),
            }
        }
        assert_eq!(by_color.len(), 2, "nothing for zero");
        let ratio = by_color[0].1 / by_color[1].1;
        assert!((ratio - 3.0).abs() < 0.1, "{ratio}");
    }

    #[test]
    fn labels_stay_in_the_chart_and_clear_of_each_other() {
        for &form in Form::ALL.iter().skip(1) {
            for legend in [Legend::Auto, Legend::Right, Legend::Bottom] {
                for values in [false, true] {
                    // Numbers on two lines may meet where the lines do.
                    if values && matches!(form, Form::Line | Form::Area | Form::Scatter) {
                        continue;
                    }
                    let body = DataBody::starter(Look {
                        form,
                        legend,
                        values,
                        title: "Sales by quarter".into(),
                        title_x: "Quarter".into(),
                        title_y: "Thousands".into(),
                        ..Look::default()
                    });
                    let size = [480.0, 300.0];
                    let all = draw(&body, size, Color::BLACK);
                    let boxes: Vec<(&str, [f64; 4])> = all
                        .words
                        .iter()
                        .map(|w| {
                            let [x, y, room, tall] = w.rect;
                            let [wide, high] = [wide(&w.words, &w.look), w.look.size];
                            let left = x + (room - wide) * [0.0, 0.5, 1.0][w.look.align as usize];
                            let top = y + (tall - high) / 2.0;
                            (&*w.words, [left, top, left + wide, top + high])
                        })
                        .collect();
                    for (i, (a, [l, t, r, b])) in boxes.iter().enumerate() {
                        let inside = *l >= 0.0 && *t >= 0.0 && *r <= size[0] && *b <= size[1];
                        assert!(
                            inside,
                            "{form:?} {legend:?} {values}: {a} {:?}",
                            [l, t, r, b]
                        );
                        for (other, [x, y, u, v]) in &boxes[i + 1..] {
                            let meet = l + 1.0 < *u && x + 1.0 < *r && t + 1.0 < *v && y + 1.0 < *b;
                            assert!(!meet, "{form:?} {legend:?} {values}: {a} on {other}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_kind_stays_in_its_frame_whatever_the_cells_say() {
        let odd = [
            "\t",
            "a\tb\nc\td",
            "\tA\nx\t0",
            "\tA\tB\nx\t1e9\t-3\ny\t\t7",
            "\tA\nx\t99999999999\ny\t0.0001\nz\t5",
        ];
        for &form in Form::ALL.iter().skip(1) {
            for words in odd {
                for stack in Stack::ALL {
                    let all = chart(form, words, |look| {
                        (look.stack, look.values, look.percent) = (*stack, true, true);
                        (look.smooth, look.legend) = (true, Legend::Auto);
                    });
                    for mark in &all.marks {
                        let points = match mark {
                            Mark::Area(p, _) | Mark::Line(p, ..) => p.clone(),
                            Mark::Bar([x, y, w, h], ..) => vec![[*x, *y], [x + w, y + h]],
                            Mark::Dot(p, ..) => vec![*p],
                        };
                        for [x, y] in points {
                            let inside = (-1.0..=401.0).contains(&x) && (-1.0..=301.0).contains(&y);
                            assert!(inside, "{form:?} {words:?}: {x} {y}");
                        }
                    }
                }
            }
        }
    }
}
