//! Graphs of formulas. Only the LaTeX and the look are kept. The points are worked out from them, so
//! a curve is sharp at every size and follows its formula. They look like charts and share their
//! settings, but their axes are number lines.

pub mod plot;

use super::data::{
    self, Drawing, Form, INSET, LEAST_CHART, Legend, Mark, SWATCH, Scale, Sign, Words, cells,
    colors, resized, shorten, sketched, wide,
};
use super::frame::{Frame, View};
use super::math::{self, Highlight, MathBody, Set};
use super::text::{self, Sizing, places};
use super::{AlignX, AlignY};
use crate::canvas::page_morph::Thread;
use crate::file::Stored;
use crate::math::solver::Style;
use plot::{Ask, P, Plot};
use rune::rune_json::Value;
use rune::{Color, El, Shape};
use std::sync::{Arc, Mutex, PoisonError};

/// The styles a graph can have, in the order they are offered. Slices of a whole and a web of names
/// have nothing to do with a function, so there are none.
pub const FORMS: [Form; 6] = [
    Form::Line,
    Form::Area,
    Form::Scatter,
    Form::Columns,
    Form::Bars,
    Form::Table,
];
/// The same as their names.
pub const NAMES: &[&str] = &["Line", "Area", "Scatter", "Columns", "Bars", "Table"];

/// Everything about a graph but its formula.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// What it shares with charts. The ends given there are those of the upright axis.
    pub chart: data::Look,
    /// Ends of the other axis. Without any it shows what matters.
    pub x_min: String,
    pub x_max: String,
    /// How far apart single values are.
    pub step: String,
    /// Whether shapes such as circles keep their shape.
    pub equal: bool,
    /// Whether points where two curves meet are marked, and say where they are.
    pub crossings: bool,
    pub coordinates: bool,
}

impl Default for Look {
    fn default() -> Self {
        let chart = data::Look::default();
        Self {
            chart: data::Look {
                form: Form::Line,
                text: text::Look {
                    size: 14.0,
                    ..chart.text
                },
                stroke: 2.5,
                shade: 18.0,
                zero: false,
                short: false,
                ..chart
            },
            x_min: String::new(),
            x_max: String::new(),
            step: String::new(),
            equal: true,
            crossings: true,
            coordinates: true,
        }
    }
}

crate::file::stored!(
    Look { chart, x_min, x_max, step, equal, crossings, coordinates } or Self::default()
);

/// The number a letter of the formula stands for.
#[derive(Clone, Debug, PartialEq)]
pub struct Number {
    pub letter: String,
    pub number: f64,
}

crate::file::stored!(Number { letter, number } or Self { letter: String::new(), number: 0.0 });

#[derive(Clone)]
pub struct GraphBody {
    pub source: String,
    /// The commands of the user's own that are in it.
    pub macros: Vec<[String; 2]>,
    pub highlights: Vec<Highlight>,
    /// How its numbers are read and written. It goes along, so that a comma means the same
    /// everywhere.
    pub style: Style,
    pub values: Vec<Number>,
    pub look: Look,
    /// The last plot there was, for while the next one is worked out.
    last: Arc<Mutex<Option<Arc<Plot>>>>,
}

impl Stored for GraphBody {
    fn store(&self) -> Value {
        Value::Object(vec![
            ("source".into(), self.source.store()),
            ("macros".into(), self.macros.store()),
            ("highlights".into(), self.highlights.store()),
            ("style".into(), self.style.store()),
            ("values".into(), self.values.store()),
            ("look".into(), self.look.store()),
        ])
    }

    fn restore(from: &Value) -> Option<Self> {
        /// What a file does not mention is as usual.
        fn part<T: Stored>(from: &Value, key: &str, usual: T) -> Option<T> {
            from.get(key).map_or(Some(usual), T::restore)
        }
        from.as_object()?;
        Some(Self {
            source: part(from, "source", String::new())?,
            macros: part(from, "macros", Vec::new())?,
            highlights: part(from, "highlights", Vec::new())?,
            style: part(from, "style", Style::European)?,
            values: part(from, "values", Vec::new())?,
            look: part(from, "look", Look::default())?,
            last: Arc::default(),
        })
    }
}

impl GraphBody {
    /// `macros` are all there are. Those the formula uses go with it.
    pub fn new(source: &str, macros: &[[String; 2]], style: Style, look: Look) -> Self {
        let formula = MathBody::new(source, macros, math::Look::default());
        Self {
            source: source.into(),
            macros: formula.macros,
            highlights: Vec::new(),
            style,
            values: Vec::new(),
            look,
            last: Arc::default(),
        }
    }

    /// The same graph of another formula.
    pub fn rewritten(&self, source: &str, macros: &[[String; 2]], style: Style) -> Self {
        let new = Self::new(source, macros, style, self.look.clone());
        Self {
            highlights: self.highlights.clone(),
            values: self.values.clone(),
            last: self.last.clone(),
            ..new
        }
    }

    pub fn number(&self, letter: &str) -> Option<f64> {
        let own = self.values.iter().find(|own| own.letter == letter);
        own.map(|own| own.number)
    }

    pub fn give(&mut self, letter: &str, number: f64) {
        self.values.retain(|own| own.letter != letter);
        self.values.push(Number {
            letter: letter.into(),
            number,
        });
    }

    /// What the formula shows, or why it shows nothing.
    pub fn plan(&self) -> Result<crate::math::solver::graph::Plan, String> {
        crate::math::solver::graph::plan(&self.source, self.style, &self.pairs())
    }

    fn pairs(&self) -> Vec<(String, f64)> {
        let values = self.values.iter();
        values.map(|own| (own.letter.clone(), own.number)).collect()
    }

    fn ask(&self) -> Ask {
        let (look, chart) = (&self.look, &self.look.chart);
        let end = |words: &String| crate::math::solver::amount(words);
        let stands = matches!(chart.form, Form::Area | Form::Columns | Form::Bars);
        Ask {
            source: self.source.clone(),
            style: self.style,
            values: self.pairs(),
            ends: [&look.x_min, &look.x_max, &chart.min, &chart.max].map(end),
            zero: chart.zero || stands,
            count: match chart.form {
                Form::Scatter => 24,
                Form::Columns | Form::Bars | Form::Table => 10,
                _ => 0,
            },
            most: if chart.form == Form::Table { data::MAX_ROWS - 2 } else { 200 },
            step: end(&look.step),
        }
    }

    /// Its points. While they are worked out it is what there was before, unless `wait` says to stay
    /// for them.
    fn plot(&self, wait: bool) -> Option<Arc<Plot>> {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(plot) = plot::plot(&self.ask(), wait) {
            *last = Some(plot);
        }
        last.clone()
    }

    pub fn fit(&self, frame: &Frame) -> Frame {
        resized(frame, frame.size.map(|v| v.max(LEAST_CHART)))
    }

    pub fn reach(&self) -> f64 {
        self.look.chart.reach()
    }

    /// The drawing, and how far under the top of the frame its box begins.
    fn draw(&self, size: [f64; 2], ink: Color, wait: bool) -> (Drawing, f64) {
        let chart = &self.look.chart;
        let ink = chart.ink(ink);
        let mut p = Painter {
            body: self,
            chart,
            ink,
            label: chart.label(),
            all: Drawing::default(),
        };
        let plot = self.plot(wait);
        let form = plot.as_ref().map_or(Form::Line, |plot| shown(chart.form, plot));
        if let Some(plot) = plot.as_ref().filter(|plot| form == Form::Table && plot.wrong.is_none()) {
            let head = p.table(plot, size);
            return (p.all, head);
        }
        let mut area = [INSET, INSET, size[0] - INSET, size[1] - INSET];
        if let Some(mut title) = chart.titled(area[2] - area[0], ink) {
            title.rect[0] += INSET;
            title.rect[1] += INSET;
            area[1] += title.rect[3] + 10.0;
            p.all.words.push(title);
        }
        if let Some(plot) = plot {
            match &plot.wrong {
                Some(why) => p.sorry(why, area),
                None => p.graph(&plot, form, area),
            }
        }
        (p.all, 0.0)
    }

    pub fn view(&self, frame: &Frame, view: &View, ink: Color) -> El {
        let (drawing, head) = self.draw(frame.size, ink, false);
        self.look.chart.show(&drawing, head, frame, view, ink)
    }

    /// The drawing for a file or a picture, which waits until it is there.
    pub fn finished(&self, size: [f64; 2], ink: Color) -> (Drawing, f64) {
        self.draw(size, ink, true)
    }

    /// Its marks where they lie in the world, for a small preview.
    pub fn sketch(
        &self,
        shape: Shape,
        frame: &Frame,
        origin: [f64; 2],
        zoom: f64,
        ink: Color,
    ) -> Shape {
        sketched(self.draw(frame.size, ink, false).0, shape, frame, origin, zoom)
    }

    /// Its outline.
    pub fn lines(&self, frame: &Frame) -> Vec<Thread> {
        let [a, b, c, d] = frame.corners().map(|[x, y]| [x, y, 0.5]);
        vec![vec![a, b, c, d, a]]
    }

    /// The whole graph, if its formula or a title says `folded`.
    pub fn found(&self, size: [f64; 2], folded: &[char]) -> Vec<Vec<[f64; 4]>> {
        let formula = MathBody::new(&self.source, &[], math::Look::default());
        let chart = &self.look.chart;
        let titles = [&chart.title, &chart.title_x, &chart.title_y];
        if titles.iter().any(|words| !places(words, folded).is_empty()) {
            return vec![vec![[0.0, 0.0, size[0], size[1]]]];
        }
        formula.found(size, folded)
    }

    /// Whether it could have been made here.
    pub fn plausible(&self) -> bool {
        self.values.len() <= 60 && self.values.iter().all(|own| own.number.is_finite())
    }
}

/// Whether a style tells the truth about something.
pub fn fits(form: Form, curves: bool, shaded: bool) -> bool {
    match form {
        Form::Area => curves || shaded,
        Form::Line => !shaded,
        Form::Scatter | Form::Columns | Form::Bars | Form::Table => curves && !shaded,
        Form::Pie | Form::Donut | Form::Radar => false,
    }
}

/// The style it shows in: its own, or the first that fits once the formula is another.
fn shown(form: Form, plot: &Plot) -> Form {
    let fits = |form: &Form| fits(*form, plot.curves, plot.shaded);
    let all = std::iter::once(form).chain(FORMS);
    all.into_iter().find(fits).unwrap_or(Form::Line)
}

/// A size that suits a graph nobody gave one.
pub fn natural(form: Form, flat: bool, curves: usize) -> [f64; 2] {
    match form {
        Form::Table => [(150.0 * (curves + 1) as f64).min(900.0), 400.0],
        // Round things need as much room upwards as across.
        _ if flat => [380.0, 400.0],
        _ => [480.0, 320.0],
    }
}

/// How many places after the point a step needs.
fn digits(step: f64) -> usize {
    let even = |places: &i32| {
        let by = step * 10_f64.powi(*places);
        (by - by.round()).abs() < 1e-6 * by.abs().max(1.0)
    };
    (0..12).find(even).unwrap_or(12) as usize
}

struct Painter<'a> {
    body: &'a GraphBody,
    chart: &'a data::Look,
    ink: Color,
    label: text::Look,
    all: Drawing,
}

/// The numbers of an axis: where they are, and how they are written.
type Ticks = Vec<(f64, String)>;

impl Painter<'_> {
    fn line(&self) -> f64 {
        self.label.size * 1.25
    }

    /// A number in the notation of the graph. Without a number of `places` it is one that is short.
    fn write(&self, n: f64, places: Option<usize>) -> String {
        let chart = self.chart;
        let given = (chart.places as usize).checked_sub(1);
        let short = match n.abs() {
            size if size > 0.0 && size < 1.0 => (2 - size.log10().floor() as i32).clamp(2, 9) as usize,
            _ => 2,
        };
        let format = cells::Format {
            places: Some(given.or(places).unwrap_or(short)),
            short: chart.short,
            before: "",
            after: "",
        };
        let mut words = format.write(n).replace(',', "");
        if given.is_none() && places.is_none() && !chart.short && words.contains('.') {
            words.truncate(words.trim_end_matches('0').trim_end_matches('.').len());
        }
        match self.body.style {
            Style::European => words.replace('.', ","),
            Style::American => words,
        }
    }

    /// The same for a value of the formula, with what the settings put around it.
    fn value(&self, n: f64, places: Option<usize>) -> String {
        let words = self.write(n, places);
        let (sign, size) = match words.strip_prefix('−') {
            Some(size) => ("−", size),
            None => ("", &*words),
        };
        format!("{sign}{}{size}{}", self.chart.before, self.chart.after)
    }

    fn say(&mut self, words: String, rect: [f64; 4], x: AlignX, ink: Color) {
        let look = text::Look {
            align: x,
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
    fn say_at(&mut self, words: String, [x, y]: P, ink: Color) {
        let (w, h) = (wide(&words, &self.label) + 2.0, self.line());
        self.say(words, [x - w / 2.0, y - h / 2.0, w, h], AlignX::Center, ink);
    }

    /// Why there is no graph, in the middle of where it would be.
    fn sorry(&mut self, why: &str, [l, t, r, b]: [f64; 4]) {
        let look = text::Look {
            align: AlignX::Center,
            down: AlignY::Middle,
            sizing: Sizing::Fixed,
            ..self.label.clone()
        };
        self.all.words.push(Words {
            words: why.replace('$', ""),
            rect: [l, t, (r - l).max(1.0), (b - t).max(1.0)],
            look,
            ink: self.ink.alpha(0.6),
        });
    }

    /// A part of the formula, with its letters in the colours they have there.
    fn set(&self, source: &str) -> Arc<Set> {
        let own = MathBody {
            source: source.into(),
            macros: self.body.macros.clone(),
            look: math::Look {
                style: math::Style::Inline,
                ..math::Look::default()
            },
            highlights: self.body.highlights.clone(),
        };
        own.set()
    }

    /// How large letters of formulas are next to words.
    fn letters(&self) -> f64 {
        self.label.size * 1.2
    }

    /// Writes a formula with the middle of its left side at a point.
    fn sign(&mut self, set: Arc<Set>, [x, y]: P, size: f64, ink: Color) {
        let at = [x, y - set.size[1] * size / 2.0];
        self.all.signs.push(Sign { set, at, size, ink });
    }

    /// The colour of every part. The edge of the second half of `1 < x < 3` has that of the first.
    fn colors(&self, plot: &Plot) -> Vec<Color> {
        let named = plot.shown.iter().filter(|one| !one.name.is_empty()).count();
        let all = colors(self.chart, &vec![None; named], self.ink);
        let mut at = 0;
        let own = plot.shown.iter().map(|one| {
            at += usize::from(!one.name.is_empty());
            all.get(at.max(1) - 1).copied().unwrap_or(self.ink)
        });
        own.collect()
    }

    /// Says which formula is which, and what its letters stand for.
    fn legend(&mut self, plot: &Plot, colors: &[Color], area: &mut [f64; 4]) {
        let place = match self.chart.legend {
            Legend::None => return,
            // The formula is what a graph is about, so even a single one is named.
            Legend::Auto => Legend::Top,
            place => place,
        };
        let [l, t, r, b] = *area;
        let most = if place == Legend::Right { (r - l) * 0.4 } else { r - l };
        let named = plot.shown.iter().zip(colors).filter(|(one, _)| !one.name.is_empty());
        let mut all: Vec<(Arc<Set>, Option<Color>)> =
            named.map(|(one, color)| (self.set(&one.name), Some(*color))).collect();
        for own in &self.body.values {
            // Letters that were in the formula before are still known, but say nothing.
            if self.body.source.contains(&own.letter) {
                let number = self.write(own.number, None).replace('−', "-").replace(',', "{,}");
                all.push((self.set(&format!("{} = {number}", own.letter)), None));
            }
        }
        // Rows of entries as wide as there is room, or one under the other.
        let mut rows: Vec<(f64, Vec<(usize, f64, f64)>)> = Vec::new();
        let (mut x, mut widest) = (0.0, 0.0_f64);
        for (i, (set, color)) in all.iter().enumerate() {
            let before = if color.is_some() { SWATCH + 6.0 } else { 0.0 };
            let size = self.letters().min((most - before).max(1.0) / set.size[0].max(1e-3));
            let (w, h) = (before + set.size[0] * size, set.size[1] * size);
            if rows.is_empty() || place == Legend::Right || x + w > most + 0.5 {
                rows.push((0.0, Vec::new()));
                x = 0.0;
            }
            if let Some((high, row)) = rows.last_mut() {
                *high = high.max(h);
                row.push((i, x, size));
            }
            widest = widest.max(w);
            x += w + 16.0;
        }
        let tall = rows.iter().map(|(high, _)| high + 4.0).sum::<f64>();
        // It never takes more than half of the graph.
        if rows.is_empty() || place != Legend::Right && tall > (b - t) / 2.0 {
            return;
        }
        let (left, mut y) = match place {
            Legend::Right => {
                area[2] -= widest + 16.0;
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
        for (high, row) in rows {
            let middle = y + high / 2.0;
            for (i, x, size) in row {
                let (set, color) = all[i].clone();
                let mut at = left + x;
                if let Some(color) = color {
                    let swatch = [at, middle - SWATCH / 2.0, SWATCH, SWATCH];
                    self.all.marks.push(Mark::Bar(swatch, [3.0; 4], color));
                    at += SWATCH + 6.0;
                }
                self.sign(set, [at, middle], size, self.ink);
            }
            y += high + 4.0;
        }
    }

    /// Round numbers along an axis, as many as there is room for.
    fn ticks(&self, [low, high]: P, length: f64, across: bool, values: bool) -> Ticks {
        let mut parts = (length / if across { 56.0 } else { 38.0 }).clamp(2.0, 12.0);
        loop {
            let step = Scale::step(high - low, parts);
            let scale = Scale::new(low, high, [Some(low), Some(high)], parts);
            let places = Some(digits(step));
            let name = |n: f64| if values { self.value(n, places) } else { self.write(n, places) };
            let all: Ticks = scale.ticks.iter().map(|&n| (n, name(n))).collect();
            let widest = all.iter().map(|(_, name)| wide(name, &self.label));
            let widest = widest.fold(0.0, f64::max);
            let room = step / (high - low) * length;
            if !across || parts <= 1.0 || widest + 10.0 <= room {
                return all;
            }
            parts *= 0.7;
        }
    }

    fn graph(&mut self, plot: &Plot, form: Form, mut area: [f64; 4]) {
        let chart = self.chart;
        let colors = self.colors(plot);
        self.legend(plot, &colors, &mut area);
        let (line, quiet) = (self.line(), self.ink.alpha(0.7));

        // Titles of the axes, where charts have them.
        let room = area[2] - area[0];
        let title = |words: &str| shorten(words.trim(), &self.label, room);
        let (title_x, title_y) = (title(&chart.title_x), title(&chart.title_y));
        if !title_y.is_empty() {
            self.say(title_y, [area[0], area[1], room, line], AlignX::Left, quiet);
            area[1] += line + 8.0;
        }
        if !title_x.is_empty() {
            self.say(title_x, [area[0], area[3] - line, room, line], AlignX::Center, quiet);
            area[3] -= line + 6.0;
        }

        // Bars lie, so what changes goes up the side.
        let lying = form == Form::Bars;
        let bars = matches!(form, Form::Columns | Form::Bars);
        let half = if bars { plot.step / 2.0 } else { 0.0 };
        let along = [plot.across[0] - half, plot.across[1] + half];
        let (over, upright) = if lying { (plot.up, along) } else { (along, plot.up) };
        let [name_over, name_up] = if lying { [1, 0] } else { [0, 1] }.map(|i: usize| {
            let name = &plot.axes[i];
            (!name.is_empty()).then(|| self.set(name))
        });
        let size = self.letters();
        if let Some(set) = &name_up {
            area[1] += set.size[1] * size + 2.0;
        }
        area[2] -= name_over.as_ref().map_or(10.0, |set| set.size[0] * size + 10.0);
        let [named_over, named_up] = if lying {
            [chart.scale, chart.names]
        } else {
            [chart.names, chart.scale]
        };
        if named_over {
            area[3] -= line + 6.0;
        }
        let ticks_up = self.ticks(upright, area[3] - area[1], false, !lying);
        if named_up {
            let widest = ticks_up.iter().map(|(_, name)| wide(name, &self.label));
            area[0] += (widest.fold(0.0, f64::max) + 8.0).min((area[2] - area[0]) * 0.5);
        }
        if plot.flat && self.body.look.equal {
            // One step is as long on both axes, unless that leaves next to nothing.
            let room = [area[2] - area[0], area[3] - area[1]];
            let spans = [over[1] - over[0], upright[1] - upright[0]];
            let by = (room[0] / spans[0]).min(room[1] / spans[1]);
            let less = [0, 1].map(|i| room[i] - spans[i] * by);
            if (0..2).all(|i| less[i] < room[i] * 0.85) {
                area[0] += less[0] / 2.0;
                area[2] -= less[0] / 2.0;
                area[1] += less[1] / 2.0;
                area[3] -= less[1] / 2.0;
            }
        }
        let [l, t, r, b] = area;
        if r - l < 8.0 || b - t < 8.0 {
            return;
        }
        let ticks_over = self.ticks(over, r - l, true, lying);
        let x_of = |v: f64| l + (v - over[0]) / (over[1] - over[0]) * (r - l);
        let y_of = |v: f64| b - (v - upright[0]) / (upright[1] - upright[0]) * (b - t);
        let place = |[x, y]: P| if lying { [x_of(y), y_of(x)] } else { [x_of(x), y_of(y)] };

        // The grid, its numbers, and the axes through zero or along the edge.
        let faint = self.ink.alpha(0.13);
        for (value, name) in ticks_over {
            let x = x_of(value);
            if chart.grid {
                self.all.marks.push(Mark::Line(vec![[x, t], [x, b]], 1.0, faint));
            }
            if named_over {
                self.say_at(name, [x, b + 6.0 + line / 2.0], quiet);
            }
        }
        for (value, name) in ticks_up {
            let y = y_of(value);
            if chart.grid {
                self.all.marks.push(Mark::Line(vec![[l, y], [r, y]], 1.0, faint));
            }
            if named_up {
                self.say(name, [l - 208.0, y - line / 2.0, 200.0, line], AlignX::Right, quiet);
            }
        }
        let zero = |[low, high]: P| if low <= 0.0 && high >= 0.0 { 0.0 } else { low };
        let (axis_x, axis_y) = (x_of(zero(over)), y_of(zero(upright)));
        let strong = self.ink.alpha(0.5);
        for ends in [vec![[l, axis_y], [r, axis_y]], vec![[axis_x, t], [axis_x, b]]] {
            self.all.marks.push(Mark::Line(ends, 1.0, strong));
        }
        if let Some(set) = name_over {
            self.sign(set, [r + 6.0, axis_y], size, self.ink);
        }
        if let Some(set) = name_up {
            let [w, h] = set.size.map(|v| v * size);
            self.sign(set, [axis_x - w / 2.0, t - 2.0 - h / 2.0], size, self.ink);
        }

        let shade = (chart.shade / 100.0) as f32;
        if !plot.region.is_empty() {
            let region = plot.region.iter().map(|line| line.iter().map(|&p| place(p)).collect());
            let color = colors.first().copied().unwrap_or(self.ink);
            self.all.regions.push((region.collect(), color.alpha(color.a * shade)));
        }
        if bars {
            self.bars(plot, &colors, lying, place);
        } else if form == Form::Scatter {
            self.dots(plot, &colors, place);
        } else {
            for (one, color) in plot.shown.iter().zip(&colors) {
                if form == Form::Area {
                    let under = one.under.iter().map(|line| line.iter().map(|&p| place(p)).collect());
                    let under: data::Region = under.collect();
                    if !plot.shaded && !under.is_empty() {
                        self.all.regions.push((under, color.alpha(color.a * shade)));
                    }
                }
                for line in &one.lines {
                    let points: Vec<P> = line.iter().map(|&p| place(p)).collect();
                    let pieces = if one.dashed { dashes(&points, 7.0, 5.0) } else { vec![points] };
                    let marks = pieces.into_iter().filter(|line| line.len() > 1);
                    let width = chart.stroke.max(0.5);
                    self.all.marks.extend(marks.map(|line| Mark::Line(line, width, *color)));
                }
            }
        }
        if self.body.look.crossings {
            let points: Vec<(P, P)> = plot.crossings.iter().map(|&p| (p, place(p))).collect();
            self.crossings(&points, area);
        }
    }

    fn dots(&mut self, plot: &Plot, colors: &[Color], place: impl Fn(P) -> P) {
        let radius = (self.chart.marker / 2.0).max(1.0);
        for (x, values) in &plot.rows {
            for (value, color) in values.iter().zip(colors) {
                let Some(value) = value.filter(|v| *v >= plot.up[0] && *v <= plot.up[1]) else {
                    continue;
                };
                let at = place([*x, value]);
                self.all.marks.push(Mark::Dot(at, radius, *color));
                if self.chart.values {
                    let up = self.line() / 2.0 + radius + 2.0;
                    self.say_at(self.value(value, None), [at[0], at[1] - up], self.ink);
                }
            }
        }
    }

    /// Columns, or bars that lie: each stands in the middle of the place it belongs to.
    fn bars(&mut self, plot: &Plot, colors: &[Color], lying: bool, place: impl Fn(P) -> P) {
        let chart = self.chart;
        let i = usize::from(!lying);
        let from = 0.0_f64.clamp(plot.up[0], plot.up[1]);
        let slot = (place([plot.step, 0.0])[1 - i] - place([0.0, 0.0])[1 - i]).abs();
        let lanes = colors.len().max(1) as f64;
        let thick = chart.bar.min(slot * 0.84 / lanes).max(0.5);
        for (x, values) in &plot.rows {
            for (lane, (value, color)) in values.iter().zip(colors).enumerate() {
                let Some(value) = *value else { continue };
                let (a, mut b) = (place([*x, from]), place([*x, value.clamp(plot.up[0], plot.up[1])]));
                let by = (lane as f64 - (lanes - 1.0) / 2.0) * thick;
                let middle = a[1 - i] + by;
                b[1 - i] = middle;
                let (low, long) = (a[i].min(b[i]), (a[i] - b[i]).abs());
                let down = value < from;
                let round = chart.bar_radius.min(thick / 2.0).min(long);
                // A gap as wide as in charts keeps columns side by side apart.
                let width = (thick - if lanes > 1.0 { thick.min(2.0) * 0.5 } else { 0.0 }).max(0.5);
                let side = middle - width / 2.0;
                let (rect, corners) = match (lying, down) {
                    (true, false) => ([low, side, long, width], [0.0, round, round, 0.0]),
                    (true, true) => ([low, side, long, width], [round, 0.0, 0.0, round]),
                    (false, false) => ([side, low, width, long], [round, round, 0.0, 0.0]),
                    (false, true) => ([side, low, width, long], [0.0, 0.0, round, round]),
                };
                if long > 0.0 {
                    self.all.marks.push(Mark::Bar(rect, corners, *color));
                }
                if chart.values {
                    let words = self.value(value, None);
                    let sign = if down { -1.0 } else { 1.0 };
                    let at = if lying {
                        [b[0] + sign * (wide(&words, &self.label) / 2.0 + 5.0), b[1]]
                    } else {
                        [b[0], b[1] - sign * (self.line() / 2.0 + 2.0)]
                    };
                    self.say_at(words, at, self.ink);
                }
            }
        }
    }

    /// Marks points, and says where they are if there is room for that.
    fn crossings(&mut self, points: &[(P, P)], [l, t, r, b]: [f64; 4]) {
        /// More labels than this are a tangle.
        const MOST: usize = 12;
        let radius = (self.chart.stroke + 2.0).max(3.5);
        for (_, at) in points {
            self.all.marks.push(Mark::Dot(*at, radius, self.ink));
        }
        if !self.body.look.coordinates || points.len() > MOST {
            return;
        }
        let between = match self.body.style {
            Style::European => "; ",
            Style::American => ", ",
        };
        let mut taken: Vec<[f64; 4]> = Vec::new();
        for ([x, y], [px, py]) in points {
            let words = [x, y].map(|v| self.write(*v, None));
            let exact = [x, y].iter().zip(&words).all(|(v, words)| {
                let read = cells::number(&words.replace(',', ".")).unwrap_or(f64::NAN);
                (read - **v).abs() < 1e-7 * v.abs().max(1.0)
            });
            let near = if exact { "" } else { "≈ " };
            let words = format!("{near}({}{between}{})", words[0], words[1]);
            let (w, h) = (wide(&words, &self.label) + 2.0, self.line());
            let (right, left) = (px + radius + 4.0, px - radius - 4.0 - w);
            let (over, under) = (py - radius - h, py + radius);
            let spots = [[right, over], [left, over], [right, under], [left, under]];
            let free = spots.into_iter().find(|[x, y]| {
                let inside = *x >= l && x + w <= r && *y >= t && y + h <= b;
                let own = [*x, *y, x + w, y + h];
                inside && !taken.iter().any(|other| super::frame::overlap(own, *other))
            });
            if let Some([x, y]) = free {
                taken.push([x, y, x + w, y + h]);
                self.say(words, [x, y, w, h], AlignX::Left, self.ink);
            }
        }
    }

    /// A table of values, made as the Data tool makes them. Gives the height of its title.
    fn table(&mut self, plot: &Plot, size: [f64; 2]) -> f64 {
        let cols = plot.shown.len() + 1;
        let places = Some(digits(plot.step));
        let mut rows = vec![vec![String::new(); cols]];
        rows.extend(plot.rows.iter().map(|(x, values)| {
            let values = values.iter().map(|value| match value {
                Some(value) => self.value(*value, None),
                None => "–".into(),
            });
            std::iter::once(self.write(*x, places)).chain(values).collect()
        }));
        let count = rows.len();
        let mut look = self.chart.clone();
        look.form = Form::Table;
        look.text.align = AlignX::Center;
        (look.header_row, look.numbers) = (true, false);
        let made = |look: data::Look| {
            let mut body = data::DataBody::new(look);
            body.put(rows.clone());
            let frame = body.fit(&Frame::around([0.0, 0.0, size[0], size[1]]));
            (body, frame.size[1])
        };
        let (mut body, mut high) = made(look.clone());
        let head = body.head();
        if high > size[1] {
            // Smaller words make smaller rows.
            let by = ((size[1] - head) / (high - head)).clamp(0.2, 1.0);
            look.text.size *= by;
            look.text.padding *= by;
            (body, high) = made(look);
        }
        let rest = high - head;
        if rest > 0.0 && size[1] > head {
            body.stretch_rows((size[1] - head) / rest);
            body.fit(&Frame::around([0.0, 0.0, size[0], size[1]]));
        }
        self.all = body.draw(size, self.ink);
        let names = std::iter::once(&plot.axes[0]).chain(plot.shown.iter().map(|one| &one.name));
        for (col, name) in names.enumerate().take(if count > 0 { cols } else { 0 }) {
            let [x, y, w, h] = body.cell_box([0, col], size[0]);
            let set = self.set(name);
            let most = [w - 8.0, h - 2.0].map(|v| v.max(1.0));
            let fit = (most[0] / set.size[0].max(1e-3)).min(most[1] / set.size[1].max(1e-3));
            let letters = self.letters().min(fit);
            let at = [x + (w - set.size[0] * letters) / 2.0, y + h / 2.0];
            let ink = self.chart.header_ink.map_or(self.ink, Color::srgb);
            self.sign(set, at, letters, ink);
        }
        head
    }
}

/// A line in pieces `on` long, `off` apart.
fn dashes(points: &[P], on: f64, off: f64) -> Vec<Vec<P>> {
    let mut all: Vec<Vec<P>> = vec![points[..1].to_vec()];
    let (mut draws, mut left) = (true, on);
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let long = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut at = 0.0;
        while long - at > left {
            at += left;
            let p = [0, 1].map(|i| a[i] + (b[i] - a[i]) * at / long);
            if draws {
                all.last_mut().expect("begins with one").push(p);
            } else {
                all.push(vec![p]);
            }
            draws = !draws;
            left = if draws { on } else { off };
        }
        left -= long - at;
        if draws {
            all.last_mut().expect("begins with one").push(b);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(source: &str, form: Form, style: Style) -> Drawing {
        let mut look = Look::default();
        look.chart.form = form;
        let body = GraphBody::new(source, &[], style, look);
        body.finished([480.0, 320.0], Color::BLACK).0
    }

    #[test]
    fn numbers_follow_the_notation_and_the_axes_are_a_number_line() {
        let says = |style, wanted: &str| {
            let all = drawn(r"y = 2x \\ y = x + \frac{1}{2}", Form::Line, style).words;
            assert!(all.iter().any(|words| words.words == wanted), "{wanted}");
        };
        says(Style::American, "0");
        says(Style::American, "(0.5, 1)");
        says(Style::European, "(0,5; 1)");
    }

    #[test]
    fn every_style_draws_what_it_can_and_a_table_says_where_there_is_nothing() {
        for form in FORMS {
            let drawing = drawn("y = x^2 - 3", form, Style::American);
            assert!(drawing.marks.len() > 3, "{form:?}");
        }
        let table = drawn(r"y = \frac{1}{x}", Form::Table, Style::American);
        assert!(table.words.iter().any(|words| words.words == "–"));
        // A circle has no single values, so it stays a line.
        let circle = drawn("x^2 + y^2 = 9", Form::Table, Style::American);
        assert!(circle.marks.iter().any(|mark| matches!(mark, Mark::Line(line, ..) if line.len() > 50)));
        assert_eq!(drawn("y > x", Form::Line, Style::American).regions.len(), 1);
    }

    #[test]
    fn a_graph_comes_back_from_a_file_as_it_was() {
        let mut body = GraphBody::new("y = ax", &[], Style::European, Look::default());
        body.give("a", 1.5);
        let back = GraphBody::restore(&body.store()).unwrap();
        assert_eq!((back.source, back.values, back.look), (body.source, body.values, body.look));
    }

    #[test]
    fn dashes_keep_their_length_around_corners() {
        let all = dashes(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], 7.0, 5.0);
        let long = |line: &Vec<P>| -> f64 {
            line.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum()
        };
        assert_eq!(all.iter().map(long).collect::<Vec<_>>(), [7.0, 7.0]);
    }
}
