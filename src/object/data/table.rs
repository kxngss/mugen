//! Tables: where their rows, columns and cells lie, dragging the borders between them, and painting
//! them.

use super::DataBody;
use super::Drawing;
use super::LEAST;
use super::Lines;
use super::Mark;
use super::Words;
use super::cells;
use super::corner;
use super::over;
use crate::object::AlignX;
use crate::object::frame::Frame;
use crate::object::text::{self, Sizing};
use rune::Color;

impl DataBody {
    /// Where the columns of a table begin, and the last one ends.
    pub(super) fn edges(&self, width: f64) -> Vec<f64> {
        let cols = &self.cols[..self.size()[1]];
        let all = cols.iter().sum::<f64>().max(1e-9);
        let mut x = 0.0;
        std::iter::once(0.0)
            .chain(cols.iter().map(|w| {
                x += w / all * width;
                x
            }))
            .collect()
    }

    /// Where the rows of a table begin, and the last one ends.
    pub(super) fn floors(&self) -> Vec<f64> {
        let mut y = self.head();
        std::iter::once(y)
            .chain(self.heights.iter().map(|h| {
                y += h;
                y
            }))
            .collect()
    }

    /// The box of a table's cell, `[x, y, width, height]` from the top left of the frame.
    pub fn cell_box(&self, [row, col]: [usize; 2], width: f64) -> [f64; 4] {
        let (xs, ys) = (self.edges(width), self.floors());
        let row = row.min(ys.len().saturating_sub(2));
        [
            xs[col],
            ys[row],
            xs[col + 1] - xs[col],
            ys[row + 1] - ys[row],
        ]
    }

    /// The cell of a table at a point of the board.
    pub fn cell_at(&self, frame: &Frame, at: [f64; 2]) -> Option<[usize; 2]> {
        let [x, y] = corner(frame, at);
        let inside = |edges: &[f64], v| edges.windows(2).position(|e| v >= e[0] && v < e[1]);
        Some([
            inside(&self.floors(), y)?,
            inside(&self.edges(frame.size[0]), x)?,
        ])
    }

    /// The border between two columns (0) or under a row (1) that is `reach` from a point.
    pub fn border_at(&self, frame: &Frame, at: [f64; 2], reach: f64) -> Option<(usize, usize)> {
        if !self.is_table() {
            return None;
        }
        let p = corner(frame, at);
        let (xs, ys) = (self.edges(frame.size[0]), self.floors());
        if p[0] < 0.0 || p[0] > frame.size[0] || p[1] < ys[0] || p[1] > frame.size[1] {
            return None;
        }
        let near = |edges: &[f64], v: f64| {
            let inner = 1..edges.len() - 1;
            inner.clone().find(|&i| (edges[i] - v).abs() <= reach)
        };
        near(&xs, p[0])
            .map(|i| (0, i - 1))
            .or_else(|| near(&ys, p[1]).map(|i| (1, i - 1)))
    }

    /// Moves the border after a column or row by some points.
    pub fn move_border(&mut self, frame: &Frame, (axis, i): (usize, usize), by: f64) -> Frame {
        if axis == 0 {
            let all = self.cols[..self.size()[1]].iter().sum::<f64>();
            let point = all / frame.size[0].max(1e-9);
            let (a, b) = (self.cols[i], self.cols[i + 1]);
            let least = (LEAST * point).min(a).min(b);
            let by = (by * point).clamp(least - a, b - least);
            self.cols[i] += by;
            self.cols[i + 1] -= by;
        } else {
            self.rows[i] = (self.heights[i] + by).max(0.0);
        }
        self.fit(frame)
    }

    fn heads(&self, [row, col]: [usize; 2]) -> bool {
        self.look.header_row && row == 0 || self.look.header_col && col == 0
    }

    /// How the words of a cell are set. `counts` says whether its column holds numbers.
    pub(super) fn cell_look(&self, at: [usize; 2], counts: bool) -> text::Look {
        let cell = &self.cells[at[0]][at[1]];
        let mut look = self.look.text.clone();
        look.sizing = Sizing::Height;
        if self.heads(at) || cell.bold {
            look.weight = self.look.header_weight.max(look.weight);
        }
        if self.heads(at) {
            look.color = self.look.header_ink.or(look.color);
        }
        if let Some(align) = cell.align {
            look.align = align;
        } else if self.look.numbers && counts && look.align == AlignX::Left {
            look.align = AlignX::Right;
        }
        look
    }

    /// Whether everything under a column's name is a number.
    pub(super) fn counts(&self, col: usize) -> bool {
        let rows = self.size()[0];
        let first = usize::from(self.look.header_row).min(rows);
        let mut words = self.cells[first..rows]
            .iter()
            .map(|row| row[col].words.trim())
            .filter(|w| !w.is_empty())
            .peekable();
        words.peek().is_some() && words.all(|w| cells::number(w).is_some())
    }

    /// The look of a cell and the ink its words show in, for the field that is over it.
    pub fn writing(&self, at: [usize; 2], ink: Color) -> (text::Look, Color) {
        let look = self.cell_look(at, self.counts(at[1]));
        let back = self.cells[at[0]][at[1]].back;
        let ink = self.ink(ink);
        let ink = match (look.color, back) {
            (Some(rgb), _) => Color::srgb(rgb),
            (None, Some(back)) => over(Color::srgb(back), ink),
            (None, None) => ink,
        };
        (look, ink)
    }

pub(super) fn table(&self, [width, _]: [f64; 2], ink: Color) -> Drawing {
        let look = &self.look;
        let [rows, cols] = self.size();
        let (xs, ys) = (self.edges(width), self.floors());
        let mut all = Drawing::default();
        if ys.len() != rows + 1 {
            return all;
        }
        let tint = |color: Option<u32>, share: f64| {
            color.map_or(ink, Color::srgb).alpha((share / 100.0) as f32)
        };
        let (left, top, right, bottom) = (0.0, ys[0], width, ys[rows]);
        let mut fill = |[l, t, r, b]: [f64; 4], color: Color| {
            if r > l && b > t {
                all.marks
                    .push(Mark::Bar([l, t, r - l, b - t], [0.0; 4], color));
            }
        };
        let first = usize::from(look.header_row);
        if look.stripes {
            for r in (first + 1..rows).step_by(2) {
                fill(
                    [left, ys[r], right, ys[r + 1]],
                    tint(look.stripe_color, look.stripe_opacity),
                );
            }
        }
        if look.header_opacity > 0.0 {
            let color = tint(look.header_fill, look.header_opacity);
            if look.header_row {
                fill([left, top, right, ys[1]], color);
            }
            // A quiet second header, so the corner is not painted twice.
            if look.header_col {
                fill([left, ys[first], xs[1], bottom], color.alpha(color.a * 0.6));
            }
        }
        for r in 0..rows {
            for c in 0..cols {
                if let Some(back) = self.cells[r][c].back {
                    fill([xs[c], ys[r], xs[c + 1], ys[r + 1]], Color::srgb(back));
                }
            }
        }
        let color = tint(look.line_color, look.line_opacity);
        let line = |a: [f64; 2], b: [f64; 2], strong: bool| {
            let color = if strong {
                color.alpha((color.a * 1.8).min(1.0))
            } else {
                color
            };
            Mark::Line(vec![a, b], look.line_width, color)
        };
        if look.line_width > 0.0 {
            if matches!(look.lines, Lines::Rows | Lines::All) {
                for (r, &y) in ys.iter().enumerate().take(rows).skip(1) {
                    let strong = r == 1 && look.header_row;
                    all.marks.push(line([left, y], [right, y], strong));
                }
            }
            if matches!(look.lines, Lines::Columns | Lines::All) {
                for &x in &xs[1..cols] {
                    all.marks.push(line([x, top], [x, bottom], false));
                }
            }
            if look.lines == Lines::All && look.border == 0.0 {
                let round = [[left, top], [right, top], [right, bottom], [left, bottom]];
                for i in 0..4 {
                    all.marks.push(line(round[i], round[(i + 1) % 4], false));
                }
            }
        }
        all.words.extend(self.title(width, ink));
        for c in 0..cols {
            let counts = self.counts(c);
            for r in 0..rows {
                let cell = &self.cells[r][c];
                if cell.words.is_empty() || self.hidden == Some([r, c]) {
                    continue;
                }
                let ink = cell.back.map_or(ink, |back| over(Color::srgb(back), ink));
                all.words.push(Words {
                    words: cell.words.clone(),
                    rect: [xs[c], ys[r], xs[c + 1] - xs[c], ys[r + 1] - ys[r]],
                    look: self.cell_look([r, c], counts),
                    ink,
                });
            }
        }
        all
    }
}
