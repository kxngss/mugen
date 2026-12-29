//! Tables and charts: the same cells, shown either way.

pub mod cells;
mod chart;
mod table;

pub use chart::{INSET, SWATCH, Scale, colors};

use super::blend::Blend;
use super::frame::{Frame, View};
use super::math::Set;
use super::shape::{self, ShapeBody};
use super::text::parts::Parts;
use super::text::{self, Sizing};
use super::{AlignX, AlignY, Body, Object};
use crate::canvas::page_morph::Thread;
use crate::formats::scene::Matrix;
use crate::tools::field::choices;
use rune::{Color, El, FillRule, LineCap, Shape, el};
use std::sync::Arc;

choices!(Form {
    Table = "Table", Columns = "Columns", Bars = "Bars", Line = "Line", Area = "Area",
    Pie = "Pie", Donut = "Donut", Scatter = "Scatter", Radar = "Radar",
});
choices!(Lines { Rows = "Rows", All = "All", Columns = "Columns", None = "None" });
choices!(Stack { Beside = "Side by side", Stacked = "Stacked", Full = "100%" });
choices!(Legend { Auto = "Auto", Top = "Top", Right = "Right", Bottom = "Bottom", None = "None" });
choices!(Palette { Mixed = "Mixed", Single = "One colour", Greys = "Greys", Own = "Own" });
choices!(Places { Auto = "Auto", Zero = "0", One = "0.0", Two = "0.00", Three = "0.000" });

pub const MAX_ROWS: usize = 60;
pub const MAX_COLS: usize = 20;
/// The narrowest a column gets, and the smallest side of a chart.
const LEAST: f64 = 16.0;
pub const LEAST_CHART: f64 = 60.0;

/// Everything about a table or chart but its cells. Lengths are board points, shares are
/// percentages.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub form: Form,
    pub rows: f64,
    pub cols: f64,
    pub title: String,
    pub title_size: f64,
    pub title_align: AlignX,
    /// Whether the first row and column name what follows.
    pub header_row: bool,
    pub header_col: bool,
    pub text: text::Look,
    /// Numbers stand at the right of their column.
    pub numbers: bool,
    pub header_weight: f64,
    pub header_ink: Option<u32>,
    pub header_fill: Option<u32>,
    pub header_opacity: f64,
    pub lines: Lines,
    pub line_width: f64,
    pub line_color: Option<u32>,
    pub line_opacity: f64,
    pub stripes: bool,
    pub stripe_color: Option<u32>,
    pub stripe_opacity: f64,

    pub palette: Palette,
    pub hue: Option<u32>,
    pub own: [Option<u32>; 8],
    pub stack: Stack,
    pub bar: f64,
    pub bar_radius: f64,
    pub smooth: bool,
    pub stroke: f64,
    pub markers: bool,
    pub marker: f64,
    pub shade: f64,
    pub hole: f64,
    pub start: f64,
    pub values: bool,
    pub percent: bool,
    pub legend: Legend,
    pub names: bool,
    pub scale: bool,
    pub grid: bool,
    pub zero: bool,
    pub min: String,
    pub max: String,
    pub title_x: String,
    pub title_y: String,
    pub before: String,
    pub after: String,
    pub places: Places,
    pub short: bool,

    pub fill: Option<u32>,
    pub fill_opacity: f64,
    pub border: f64,
    pub border_color: Option<u32>,
    pub radius: f64,
    pub shadow: bool,
    pub shadow_opacity: f64,
    pub shadow_blur: f64,
    pub shadow_y: f64,
    pub opacity: f64,
    pub blend: Blend,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            form: Form::Table,
            rows: 4.0,
            cols: 3.0,
            title: String::new(),
            title_size: 20.0,
            title_align: AlignX::Left,
            header_row: true,
            header_col: true,
            text: text::Look {
                size: 15.0,
                padding: 10.0,
                down: AlignY::Middle,
                sizing: Sizing::Height,
                ..text::Look::default()
            },
            numbers: true,
            header_weight: 650.0,
            header_ink: None,
            header_fill: None,
            header_opacity: 6.0,
            lines: Lines::Rows,
            line_width: 1.0,
            line_color: None,
            line_opacity: 22.0,
            stripes: false,
            stripe_color: None,
            stripe_opacity: 4.0,
            palette: Palette::Mixed,
            hue: Some(crate::interface::theme::CHART_LIGHT[0]),
            own: crate::interface::theme::CHART_LIGHT.map(Some),
            stack: Stack::Beside,
            bar: 24.0,
            bar_radius: 4.0,
            smooth: false,
            stroke: 2.0,
            markers: true,
            marker: 8.0,
            shade: 12.0,
            hole: 62.0,
            start: 0.0,
            values: false,
            percent: false,
            legend: Legend::Auto,
            names: true,
            scale: true,
            grid: true,
            zero: true,
            min: String::new(),
            max: String::new(),
            title_x: String::new(),
            title_y: String::new(),
            before: String::new(),
            after: String::new(),
            places: Places::Auto,
            short: true,
            fill: Some(0xff_ffff),
            fill_opacity: 0.0,
            border: 0.0,
            border_color: None,
            radius: 0.0,
            shadow: false,
            shadow_opacity: 25.0,
            shadow_blur: 18.0,
            shadow_y: 6.0,
            opacity: 100.0,
            blend: Blend::Normal,
        }
    }
}

impl Look {
    /// What automatic colours show in: the page's ink, unless the background would hide it.
    pub fn ink(&self, ink: Color) -> Color {
        if self.fill_opacity > 50.0 {
            over(self.fill.map_or(ink, Color::srgb), ink)
        } else {
            ink
        }
    }

    /// The title at the top, as wide as there is room.
    pub fn titled(&self, width: f64, ink: Color) -> Option<Words> {
        let words = self.title.trim();
        let look = text::Look {
            size: self.title_size,
            weight: 650.0,
            align: self.title_align,
            ..self.label()
        };
        (!words.is_empty()).then(|| Words {
            words: shorten(words, &look, width),
            rect: [0.0, 0.0, width, self.title_size * 1.3],
            look,
            ink,
        })
    }

    /// How words beside the cells are set: on one line, without room around them.
    pub fn label(&self) -> text::Look {
        text::Look {
            font: self.text.font.clone(),
            size: self.text.size,
            weight: self.text.weight,
            color: self.text.color,
            line_gap: 125.0,
            padding: 0.0,
            down: AlignY::Middle,
            sizing: Sizing::Auto,
            ..text::Look::default()
        }
    }

    /// How far it is painted past its frame.
    pub fn reach(&self) -> f64 {
        let shadow = if self.shadow {
            self.shadow_blur * 1.5 + self.shadow_y.abs()
        } else {
            0.0
        };
        // Lines around the outside are half beside it, and a slanted letter leans over it.
        shadow + self.line_width + self.text.size * 0.5
    }

    /// A drawing in its box, which begins `head` under the top of the frame.
    pub fn show(&self, drawing: &Drawing, head: f64, frame: &Frame, view: &View, ink: Color) -> El {
        let look = self;
        let z = view.zoom;
        let [x, y] = view.point(frame.center);
        let [w, h] = frame.size.map(|v| (v * z) as f32);
        let radius = ((look.radius * z) as f32).min(w.min(h) / 2.0);
        let top = (head * z) as f32;
        let backed = look.fill_opacity > 0.0;
        let shade = Color::BLACK.alpha((look.shadow_opacity / 100.0) as f32);
        let mut back = el()
            .absolute(0.0, top)
            .size(w, (h - top).max(0.0))
            .radius(radius);
        if backed {
            back = back.fill(
                look.fill
                    .map_or(ink, Color::srgb)
                    .alpha((look.fill_opacity / 100.0) as f32),
            );
            if look.shadow {
                back = back.box_shadow(rune::Shadow {
                    x: 0.0,
                    y: (look.shadow_y * z) as f32,
                    blur: (look.shadow_blur * z) as f32,
                    spread: 0.0,
                    color: shade,
                    inset: false,
                });
            }
        }
        let at = |[x, y]: [f64; 2]| [(x * z) as f32, (y * z) as f32 - top];
        let marks = paint(drawing, Shape::new(), z, at);
        let to = Matrix([z, 0.0, 0.0, z, 0.0, -head * z]);
        let marks = drawing.signs.iter().fold(marks, |shape, sign| {
            sign.set.paint(shape, &to.after(&sign.place()), sign.ink)
        });
        let mut painted = el().absolute(0.0, top).size(w, (h - top).max(0.0));
        if radius > 0.0 {
            painted = painted.clip_rounded(radius);
        }
        let painted = painted.child(el().absolute(0.0, 0.0).w_full().h_full().shape(marks));
        let mut place = el()
            .absolute(x - w / 2.0, y - h / 2.0)
            .size(w, h)
            .rotate(frame.angle as f32)
            .child(back)
            .child(painted)
            .children(drawing.words.iter().map(|words| {
                let [x, y, w, h] = words.rect;
                el().absolute((x * z) as f32, (y * z) as f32)
                    .size((w * z) as f32, (h * z) as f32)
                    .child(words.look.lay(
                        &words.words,
                        &Parts::default(),
                        [w, h],
                        z,
                        words.ink,
                        None,
                    ))
            }));
        if look.border > 0.0 {
            place = place.child(
                el().absolute(0.0, top)
                    .size(w, (h - top).max(0.0))
                    .radius(radius)
                    .border(
                        (look.border * z) as f32,
                        look.border_color.map_or(look.ink(ink), Color::srgb),
                    ),
            );
        }
        if look.shadow && !backed {
            place = place.drop_shadow(
                0.0,
                (look.shadow_y * z) as f32,
                (look.shadow_blur * z) as f32,
                shade,
            );
        }
        place
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub words: String,
    /// Behind the words. On a name it is also the colour of what it names in a chart.
    pub back: Option<u32>,
    pub bold: bool,
    pub align: Option<AlignX>,
}

#[derive(Clone)]
pub struct DataBody {
    pub look: Look,
    /// At least as many as show, so fewer rows or columns lose nothing.
    cells: Vec<Vec<Cell>>,
    /// Widths next to each other, and the least height of each row in points.
    cols: Vec<f64>,
    rows: Vec<f64>,
    /// Height of each row as it was last laid out.
    heights: Vec<f64>,
    /// The cell a field is over.
    pub hidden: Option<[usize; 2]>,
}

crate::file::stored!(DataBody { look, cells, cols, rows, heights, hidden } or Self::new(Look::default()), |it| {
    // A cell hides only while a field is over it, and there is none in a file.
    it.hidden = None;
    it.grow();
    if it.is_table() {
        it.heights.resize(it.size()[0], 0.0);
    }
});

/// One piece of a drawing, in points from the top left of the frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Area(Vec<[f64; 2]>, Color),
    Line(Vec<[f64; 2]>, f64, Color),
    /// `[x, y, width, height]` and its corners from the top left on.
    Bar([f64; 4], [f64; 4], Color),
    Dot([f64; 2], f64, Color),
}

/// Words in a box, laid out like any text.
pub struct Words {
    pub words: String,
    pub rect: [f64; 4],
    pub look: text::Look,
    pub ink: Color,
}

/// A formula with its top left corner at a point.
pub struct Sign {
    pub set: Arc<Set>,
    pub at: [f64; 2],
    pub size: f64,
    pub ink: Color,
}

impl Sign {
    /// From the outlines to the points of the drawing.
    pub fn place(&self) -> Matrix {
        Matrix([self.size, 0.0, 0.0, self.size, self.at[0], self.at[1]])
    }
}

/// What is inside of lines, but not what is inside of two of them.
pub type Region = Vec<Vec<[f64; 2]>>;

#[derive(Default)]
pub struct Drawing {
    /// Regions lie under the marks, and signs over them. Only graphs have any.
    pub regions: Vec<(Region, Color)>,
    pub marks: Vec<Mark>,
    pub words: Vec<Words>,
    pub signs: Vec<Sign>,
}

impl DataBody {
    pub fn new(look: Look) -> Self {
        let mut body = Self {
            look,
            cells: Vec::new(),
            cols: Vec::new(),
            rows: Vec::new(),
            heights: Vec::new(),
            hidden: None,
        };
        body.grow();
        body
    }

    /// Gives the columns their widths next to each other, and the rows their least heights.
    pub fn measured(&mut self, cols: &[f64], rows: &[f64]) {
        for (own, given) in self.cols.iter_mut().zip(cols) {
            *own = *given;
        }
        for (own, given) in self.rows.iter_mut().zip(rows) {
            *own = *given;
        }
    }

    /// Something to start from: an empty table, or a chart of made-up numbers to type over.
    pub fn starter(look: Look) -> Self {
        let mut body = Self::new(look);
        let numbers: &[&[&str]] = match body.look.form {
            Form::Table => return body,
            Form::Scatter => &[
                &["X", "Series 1", "Series 2"],
                &["1", "3", "6"],
                &["2", "5", "5"],
                &["4", "6", "8"],
                &["5", "9", "7"],
                &["7", "8", "11"],
                &["8", "12", "10"],
            ],
            Form::Pie | Form::Donut => &[
                &["", "Share"],
                &["First", "42"],
                &["Second", "27"],
                &["Third", "19"],
                &["Fourth", "12"],
            ],
            _ => &[
                &["", "Series 1", "Series 2"],
                &["First", "12", "8"],
                &["Second", "18", "13"],
                &["Third", "15", "17"],
                &["Fourth", "24", "19"],
            ],
        };
        let rows = numbers
            .iter()
            .map(|row| row.iter().map(|w| (*w).to_owned()).collect());
        body.put(rows.collect());
        body
    }

    /// Takes these cells over as all there is.
    pub fn put(&mut self, rows: Vec<Vec<String>>) {
        self.look.rows = rows.len().clamp(1, MAX_ROWS) as f64;
        let widest = rows.iter().map(Vec::len).max().unwrap_or(1);
        self.look.cols = widest.clamp(1, MAX_COLS) as f64;
        self.cells.clear();
        self.grow();
        self.fill([0, 0], rows);
    }

    /// Writes rows of words from a cell on, with more rows and columns where they are needed.
    pub fn fill(&mut self, [row, col]: [usize; 2], rows: Vec<Vec<String>>) {
        let widest = rows.iter().map(Vec::len).max().unwrap_or(0);
        let [all, wide] = self.size();
        self.look.rows = all.max(row + rows.len()).min(MAX_ROWS) as f64;
        self.look.cols = wide.max(col + widest).min(MAX_COLS) as f64;
        self.grow();
        for (r, line) in rows.into_iter().enumerate() {
            for (c, words) in line.into_iter().enumerate() {
                if let Some(cell) = self.cell_mut([row + r, col + c]) {
                    cell.words = words;
                }
            }
        }
    }

    /// Rows and columns that show.
    pub fn size(&self) -> [usize; 2] {
        [
            (self.look.rows as usize).clamp(1, MAX_ROWS),
            (self.look.cols as usize).clamp(1, MAX_COLS),
        ]
    }

    /// Makes cells for all that show.
    fn grow(&mut self) {
        let [rows, cols] = self.size();
        let wide = cols.max(self.cols.len());
        self.cols.resize(wide, 1.0);
        self.rows.resize(rows.max(self.rows.len()), 0.0);
        self.cells.resize(self.rows.len(), Vec::new());
        for row in &mut self.cells {
            row.resize(wide, Cell::default());
        }
    }

    pub fn is_table(&self) -> bool {
        self.look.form == Form::Table
    }

    pub fn cell(&self, [row, col]: [usize; 2]) -> Option<&Cell> {
        let [rows, cols] = self.size();
        (row < rows && col < cols).then(|| &self.cells[row][col])
    }

    pub fn cell_mut(&mut self, [row, col]: [usize; 2]) -> Option<&mut Cell> {
        let [rows, cols] = self.size();
        (row < rows && col < cols).then(|| &mut self.cells[row][col])
    }

    /// The cells with tabs between them, for other programs.
    pub fn tabbed(&self) -> String {
        let [rows, cols] = self.size();
        let write = |cell: &Cell| {
            let words = &cell.words;
            if words.contains(['\t', '\n']) || words.starts_with('"') {
                format!("\"{}\"", words.replace('"', "\"\""))
            } else {
                words.clone()
            }
        };
        let row = |row: &Vec<Cell>| row[..cols].iter().map(write).collect::<Vec<_>>().join("\t");
        self.cells[..rows]
            .iter()
            .map(row)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Adds an empty row that becomes the one at `at`.
    pub fn insert_row(&mut self, at: usize) {
        if self.size()[0] < MAX_ROWS {
            self.look.rows += 1.0;
            self.cells
                .insert(at, vec![Cell::default(); self.cols.len()]);
            self.rows.insert(at, 0.0);
        }
    }

    /// Adds an empty column, as wide as they are on average.
    pub fn insert_col(&mut self, at: usize) {
        let cols = self.size()[1];
        if cols < MAX_COLS {
            let width = self.cols[..cols].iter().sum::<f64>() / cols as f64;
            self.look.cols += 1.0;
            self.cols.insert(at, width);
            for row in &mut self.cells {
                row.insert(at, Cell::default());
            }
        }
    }

    pub fn remove_row(&mut self, at: usize) {
        if self.size()[0] > 1 {
            self.look.rows -= 1.0;
            self.cells.remove(at);
            self.rows.remove(at);
        }
    }

    pub fn remove_col(&mut self, at: usize) {
        if self.size()[1] > 1 {
            self.look.cols -= 1.0;
            self.cols.remove(at);
            for row in &mut self.cells {
                row.remove(at);
            }
        }
    }

    /// Makes rows of the columns.
    pub fn turn(&mut self) {
        let [rows, cols] = self.size();
        if rows > MAX_COLS {
            return;
        }
        self.cells = (0..cols)
            .map(|c| (0..rows).map(|r| self.cells[r][c].clone()).collect())
            .collect();
        (self.look.rows, self.look.cols) = (cols as f64, rows as f64);
        (self.look.header_row, self.look.header_col) = (self.look.header_col, self.look.header_row);
        (self.cols, self.rows) = (vec![1.0; rows], vec![0.0; cols]);
    }

    /// Orders the rows by a column: numbers by size, then words by letter, then what is empty.
    pub fn sort(&mut self, col: usize, down: bool) {
        let first = usize::from(self.look.header_row);
        let rows = self.size()[0];
        if first >= rows {
            return;
        }
        let mut lines: Vec<(Vec<Cell>, f64)> = self.cells[first..rows]
            .iter()
            .cloned()
            .zip(self.rows[first..rows].iter().copied())
            .collect();
        lines.sort_by(|(a, _), (b, _)| {
            let (a, b) = (a[col].words.trim(), b[col].words.trim());
            let kind = |words: &str| match cells::number(words) {
                Some(_) => 0,
                None if !words.is_empty() => 1,
                None => 2,
            };
            let order = match (cells::number(a), cells::number(b)) {
                (Some(a), Some(b)) => a.total_cmp(&b),
                _ => a.to_lowercase().cmp(&b.to_lowercase()),
            };
            let order = if down { order.reverse() } else { order };
            kind(a).cmp(&kind(b)).then(order)
        });
        for (i, (cells, height)) in lines.into_iter().enumerate() {
            self.cells[first + i] = cells;
            self.rows[first + i] = height;
        }
    }

    /// Takes over another look, and gives the frame that suits it.
    pub fn relook(&mut self, frame: &Frame, look: Look) -> Frame {
        let was = self.is_table();
        let before = self.size()[1];
        self.look = look;
        self.grow();
        let mut frame = *frame;
        if self.is_table() && was {
            frame = self.widened(&frame, before);
        } else if was {
            // A chart needs more height than a few rows had.
            frame = resized(
                &frame,
                [frame.size[0], frame.size[1].max(frame.size[0] * 0.6)],
            );
        }
        self.fit(&frame)
    }

    /// The frame of a table whose number of columns was `before`, with each as wide as it was.
    pub fn widened(&self, frame: &Frame, before: usize) -> Frame {
        let sum = |n: usize| self.cols[..n.min(self.cols.len())].iter().sum::<f64>();
        let by = sum(self.size()[1]) / sum(before).max(1e-9);
        resized(frame, [frame.size[0] * by, frame.size[1]])
    }

    /// Lays the rows out and gives the frame that holds them. The top left corner stays.
    pub fn fit(&mut self, frame: &Frame) -> Frame {
        let [rows, cols] = self.size();
        if !self.is_table() {
            return resized(frame, frame.size.map(|v| v.max(LEAST_CHART)));
        }
        let width = frame.size[0].max(LEAST * cols as f64);
        let xs = self.edges(width);
        self.heights = (0..rows)
            .map(|r| {
                let need = (0..cols).map(|c| {
                    let look = self.cell_look([r, c], false);
                    let room = (xs[c + 1] - xs[c] - 2.0 * look.padding).max(1.0);
                    let words = &self.cells[r][c].words;
                    look.measure(words, &Parts::default(), Some(room))[1] + 2.0 * look.padding
                });
                need.fold(self.rows[r], f64::max)
            })
            .collect();
        let height = self.head() + self.heights.iter().sum::<f64>();
        resized(frame, [width, height])
    }

    /// Makes every column as wide as its longest words, within reason, and gives their sum.
    pub fn natural(&mut self) -> f64 {
        let [rows, cols] = self.size();
        for c in 0..cols {
            let widest = (0..rows).map(|r| {
                let look = self.cell_look([r, c], false);
                wide(&self.cells[r][c].words, &look) + 2.0 * look.padding + 2.0
            });
            self.cols[c] = widest.fold(56.0, f64::max).min(280.0);
        }
        self.cols[..cols].iter().sum()
    }

    /// Makes the rows `by` as high, as far as their words let them.
    pub fn stretch_rows(&mut self, by: f64) {
        for (row, now) in self.rows.iter_mut().zip(&self.heights) {
            *row = now * by;
        }
    }

    /// Height of the title over a table.
    pub fn head(&self) -> f64 {
        if self.look.title.trim().is_empty() {
            0.0
        } else {
            (self.look.title_size * 1.3 + 10.0).round()
        }
    }

/// What automatic colours show in: the page's ink, unless the background would hide it.
    pub fn ink(&self, ink: Color) -> Color {
        self.look.ink(ink)
    }

    pub fn draw(&self, size: [f64; 2], ink: Color) -> Drawing {
        let ink = self.ink(ink);
        if self.is_table() {
            self.table(size, ink)
        } else {
            chart::draw(self, size, ink)
        }
    }

fn title(&self, width: f64, ink: Color) -> Option<Words> {
        self.look.titled(width, ink)
    }

    fn label(&self) -> text::Look {
        self.look.label()
    }

    /// Puts `with` where its titles and the cells that show say `folded`: everywhere, or only the
    /// `only`th time in the order of `found`. Returns how often.
    pub fn replace(&mut self, folded: &[char], with: &str, only: Option<usize>) -> usize {
        let [rows, cols] = self.size();
        let look = &mut self.look;
        let axes = !matches!(
            look.form,
            Form::Table | Form::Pie | Form::Donut | Form::Radar
        );
        let mut all: Vec<&mut String> = vec![&mut look.title];
        if axes {
            all.extend([&mut look.title_y, &mut look.title_x]);
        }
        let cells = self.cells.iter_mut().take(rows);
        all.extend(cells.flat_map(|row| row.iter_mut().take(cols).map(|cell| &mut cell.words)));
        let (mut met, mut done) = (0, 0);
        for words in all {
            done += text::swapped(words, None, folded, with, &mut met, only);
        }
        done
    }

    /// Where its title, its axes and the cells that show say `folded`, as `text::Look::found` has it.
    /// What a chart does not write out word for word is marked as the whole chart.
    pub fn found(&self, size: [f64; 2], folded: &[char]) -> Vec<Vec<[f64; 4]>> {
        let [rows, cols] = self.size();
        let look = &self.look;
        let axes = !matches!(
            look.form,
            Form::Table | Form::Pie | Form::Donut | Form::Radar
        );
        let titles = [
            (&look.title, true),
            (&look.title_y, axes),
            (&look.title_x, axes),
        ];
        let titles = titles.into_iter().filter(|(_, shows)| *shows);
        let cells = (0..rows).flat_map(|r| (0..cols).map(move |c| [r, c]));
        let all: Vec<(&str, Option<[usize; 2]>)> = titles
            .map(|(words, _)| (words.trim(), None))
            .chain(cells.map(|at| (self.cells[at[0]][at[1]].words.as_str(), Some(at))))
            .filter(|(words, _)| !text::places(words, folded).is_empty())
            .collect();
        if all.is_empty() {
            return Vec::new();
        }
        let drawn = self.draw(size, Color::BLACK).words;
        let mut hits = Vec::new();
        for (words, at) in all {
            let cell = at.filter(|_| self.is_table());
            let place = cell.map(|at| self.cell_box(at, size[0]));
            let shown = drawn.iter().find(|w| match place {
                Some(place) => w.rect == place,
                // A number in a chart is a length, and the same one beside it a coincidence.
                None => w.words == words.trim() && (at.is_none() || cells::number(words).is_none()),
            });
            let mut boxes = shown.map_or_else(Vec::new, |w| {
                let [x, y, width, height] = w.rect;
                w.look
                    .found(&w.words, &Parts::default(), [width, height], folded)
                    .into_iter()
                    .map(|hit| {
                        hit.iter()
                            .map(|b| [x + b[0], y + b[1], b[2], b[3]])
                            .collect()
                    })
                    .collect()
            });
            let whole = vec![place.unwrap_or([0.0, 0.0, size[0], size[1]])];
            boxes.resize(text::places(words, folded).len(), whole);
            hits.append(&mut boxes);
        }
        hits
    }

    pub fn reach(&self) -> f64 {
        self.look.reach()
    }

    pub fn view(&self, frame: &Frame, view: &View, ink: Color) -> El {
        // The title of a table stands over its box.
        let head = if self.is_table() { self.head() } else { 0.0 };
        self.look.show(&self.draw(frame.size, ink), head, frame, view, ink)
    }

    /// The same drawing as shapes and texts of their own, the lowest first, for programs that have
    /// no tables or charts.
    pub fn taken_apart(&self, frame: &Frame, ink: Color) -> Vec<Object> {
        let look = &self.look;
        let half = frame.size.map(|v| v / 2.0);
        let still = Frame {
            flip: [false; 2],
            ..*frame
        };
        let world = |[x, y]: [f64; 2]| still.to_world([x - half[0], y - half[1]]);
        let boxed = |[x, y, w, h]: [f64; 4]| Frame {
            center: world([x + w / 2.0, y + h / 2.0]),
            size: [w, h],
            ..still
        };
        let shape = |id: &str, look: shape::Look| ShapeBody::new(shape::entry(id), look);
        let filled = |color: Color| shape::Look {
            fill: shape::Fill::Solid,
            color: Some(rgb(color)),
            fill_opacity: f64::from(color.a) * 100.0,
            stroke: false,
            ..shape::Look::default()
        };
        let lined = |color: Color, width: f64| shape::Look {
            stroke_color: Some(rgb(color)),
            stroke_opacity: f64::from(color.a) * 100.0,
            width,
            ..shape::Look::default()
        };
        let mut all = Vec::new();
        let top = if self.is_table() { self.head() } else { 0.0 };
        let whole = [0.0, top, frame.size[0], frame.size[1] - top];
        let box_of = |look: shape::Look| {
            let mut body = shape("rect", look);
            body.radius = self.look.radius;
            Object::new(boxed(whole), Body::Shape(body))
        };
        if look.fill_opacity > 0.0 {
            let back = look.fill.map_or(ink, Color::srgb);
            all.push(box_of(filled(
                back.alpha((look.fill_opacity / 100.0) as f32),
            )));
        }
        let drawing = self.draw(frame.size, ink);
        for mark in &drawing.marks {
            all.push(match mark {
                Mark::Bar(rect, radii, color) => {
                    let mut body = shape("rect", filled(*color));
                    body.radius = radii.iter().copied().fold(0.0, f64::max);
                    Object::new(boxed(*rect), Body::Shape(body))
                }
                Mark::Dot([x, y], r, color) => Object::new(
                    boxed([x - r, y - r, 2.0 * r, 2.0 * r]),
                    Body::Shape(shape("circle", filled(*color))),
                ),
                Mark::Area(points, _) | Mark::Line(points, ..) => {
                    let mut body = match mark {
                        Mark::Line(_, width, color) => {
                            let id = if points.len() == 2 {
                                "line"
                            } else {
                                "polyline"
                            };
                            shape(id, lined(*color, *width))
                        }
                        Mark::Area(_, color) | Mark::Bar(.., color) | Mark::Dot(.., color) => {
                            shape("freeform", filled(*color))
                        }
                    };
                    let mut frame = Frame::default();
                    let points: Vec<[f64; 2]> = points.iter().map(|&p| world(p)).collect();
                    body.place(&mut frame, &points);
                    Object::new(frame, Body::Shape(body))
                }
            });
        }
        if look.border > 0.0 {
            let color = look.border_color.map_or(self.ink(ink), Color::srgb);
            all.push(box_of(lined(color, look.border)));
        }
        for words in drawing.words {
            let mut look = words.look;
            look.color = look.color.or(Some(rgb(words.ink)));
            look.sizing = Sizing::Fixed;
            let [x, y, w, h] = words.rect;
            // Labels are measured to the point, and another program's letters may be wider.
            if w < look.size {
                look.sizing = Sizing::Auto;
            }
            let body = text::TextBody::new(words.words, look);
            all.push(Object::new(boxed([x, y, w, h]), Body::Text(body)));
        }
        for object in &mut all {
            match &mut object.body {
                Body::Shape(shape) => shape.look.opacity = look.opacity,
                Body::Text(text) => text.look.opacity = look.opacity,
                _ => {}
            }
        }
        all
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
        sketched(self.draw(frame.size, ink), shape, frame, origin, zoom)
    }

    /// Its outline, and the rows of a table.
    pub fn lines(&self, frame: &Frame) -> Vec<Thread> {
        let still = Frame {
            flip: [false; 2],
            ..*frame
        };
        let [w, h] = frame.size.map(|v| v / 2.0);
        let line = |points: &[[f64; 2]]| -> Thread {
            let world = points.iter().map(|&p| still.to_world(p));
            world.map(|[x, y]| [x, y, 0.5]).collect()
        };
        let mut all = vec![line(&[[-w, -h], [w, -h], [w, h], [-w, h], [-w, -h]])];
        if self.is_table() {
            let floors = self.floors();
            let inner = floors.iter().take(self.heights.len()).skip(1);
            all.extend(inner.map(|y| line(&[[-w, y - h], [w, y - h]])));
        }
        all
    }
}

/// The marks of a drawing where they lie in the world, for a small preview.
pub fn sketched(
    mut drawing: Drawing,
    shape: Shape,
    frame: &Frame,
    origin: [f64; 2],
    zoom: f64,
) -> Shape {
    let half = frame.size.map(|v| v / 2.0);
    let still = Frame {
        flip: [false; 2],
        ..*frame
    };
    let at = |[x, y]: [f64; 2]| {
        let p = still.to_world([x - half[0], y - half[1]]);
        [0, 1].map(|i| (origin[i] + p[i] * zoom) as f32)
    };
    // A bar that is turned needs its corners.
    for mark in &mut drawing.marks {
        if let Mark::Bar([x, y, w, h], _, color) = *mark {
            *mark = Mark::Area(vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]], color);
        }
    }
    paint(&drawing, shape, zoom, at)
}

/// Paints the regions and marks of a drawing, with `at` telling where its points are and `zoom` how
/// large.
fn paint(
    drawing: &Drawing,
    shape: Shape,
    zoom: f64,
    at: impl Fn([f64; 2]) -> [f32; 2] + Copy,
) -> Shape {
    let shape = drawing.regions.iter().fold(shape, |shape, (region, color)| {
        let lines = region.iter().map(|line| line.iter().map(|&p| at(p)).collect::<Vec<_>>());
        let whole = lines.fold(rune::Path::new(), |whole, line| whole.polygon(line));
        shape.fill_area(&rune::Area::new(&whole, FillRule::EvenOdd), *color)
    });
    let marks = drawing.marks.iter();
    marks.fold(shape, |shape, mark| mark.paint(shape, zoom, at))
}

impl Mark {
    /// Paints it, with `at` telling where its points are and `zoom` how large.
    fn paint(&self, shape: Shape, zoom: f64, at: impl Fn([f64; 2]) -> [f32; 2]) -> Shape {
        let long = |v: f64| (v * zoom) as f32;
        match self {
            Self::Area(points, color) => {
                shape.fill(points.iter().map(|&p| at(p)).collect::<Vec<_>>(), *color)
            }
            Self::Line(points, width, color) => {
                let width = long(*width).max(0.5);
                match points[..] {
                    [a, b] => shape.segment(at(a), at(b), width, LineCap::Butt, *color),
                    _ => {
                        let points: Vec<_> = points.iter().map(|&p| at(p)).collect();
                        shape.stroke(points, width, *color)
                    }
                }
            }
            Self::Bar([x, y, w, h], radii, color) => {
                let [l, t] = at([*x, *y]);
                shape.rounded_rect_corners([l, t, long(*w), long(*h)], radii.map(long), *color)
            }
            Self::Dot(p, radius, color) => {
                let p = at(*p);
                shape.segment(p, p, long(radius * 2.0).max(1.0), LineCap::Round, *color)
            }
        }
    }
}

/// A colour as `0xrrggbb`, without how much of it shows.
pub fn rgb(color: Color) -> u32 {
    let hex = color.alpha(1.0).hex();
    u32::from_str_radix(hex.trim_start_matches('#').get(..6).unwrap_or("0"), 16).unwrap_or(0)
}

/// `frame` at another size, with its top left corner where it was.
pub(super) fn resized(frame: &Frame, size: [f64; 2]) -> Frame {
    let still = Frame {
        flip: [false; 2],
        ..*frame
    };
    let by = [0, 1].map(|i| (size[i] - frame.size[i]) / 2.0);
    Frame {
        center: still.to_world(by),
        size,
        ..still
    }
}

/// A point of the board from the top left of a frame.
fn corner(frame: &Frame, at: [f64; 2]) -> [f64; 2] {
    let still = Frame {
        flip: [false; 2],
        ..*frame
    };
    let p = still.to_local(at);
    [0, 1].map(|i| p[i] + frame.size[i] / 2.0)
}

/// `ink`, or black or white where that would not show on `back`.
pub(super) fn over(back: Color, ink: Color) -> Color {
    let back = back.luminance();
    if (back - ink.luminance()).abs() > 0.35 {
        ink
    } else if back > 0.2 {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

pub(super) fn wide(words: &str, look: &text::Look) -> f64 {
    look.measure(words, &Parts::default(), None)[0]
}

/// As much of the words as fits, with dots for the rest.
pub(super) fn shorten(words: &str, look: &text::Look, room: f64) -> String {
    if wide(words, look) <= room {
        return words.to_owned();
    }
    let letters: Vec<char> = words.chars().collect();
    let cut = |n: usize| {
        letters[..n]
            .iter()
            .collect::<String>()
            .trim_end()
            .to_owned()
            + "…"
    };
    let (mut fits, mut over) = (0, letters.len());
    while over - fits > 1 {
        let middle = (fits + over) / 2;
        if wide(&cut(middle), look) <= room {
            fits = middle;
        } else {
            over = middle;
        }
    }
    cut(fits)
}

#[cfg(test)]
mod tests;
