//! Steps with the rows of a matrix: down to steps and ones, to its inverse, and to its determinant.

use super::equation::LARGE;
use super::matrix::{Cells, unknown};
use super::node::Kind::*;
use super::node::{Fence, Node, Q};
use super::simplify::{Stuck, simple};
use super::{End, Story, Style, write};
use crate::interface::i18n::label;

type Numbers = Vec<Vec<Q>>;

pub(super) fn numbers(cells: &Cells) -> Option<Numbers> {
    let plain = |cell: &Node| simple(cell, Style::American).ok()?.plain();
    cells.iter().map(|row| row.iter().map(plain).collect()).collect()
}

pub(super) fn written(rows: &[Vec<Q>], fence: Fence, bar: Option<usize>) -> Node {
    let row = |row: &Vec<Q>| row.iter().map(|q| Node::number(*q, false)).collect();
    Node::new(Grid(fence, bar, rows.iter().map(row).collect()))
}

/// What a row is called.
fn name(row: usize, style: Style) -> String {
    match style {
        Style::European => {
            let all = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII"];
            format!(r"\mathrm{{{}}}", all[row.min(7)])
        }
        Style::American => format!("R_{{{}}}", row + 1),
    }
}

fn exchange(a: usize, b: usize, style: Style) -> String {
    format!(r"{}\leftrightarrow {}", name(a, style), name(b, style))
}

fn scale(row: usize, by: Q, style: Style) -> String {
    let (own, by) = (name(row, style), write::tex(&Node::number(by, false), style));
    match style {
        Style::European => format!(r"{by}\cdot {own}"),
        Style::American => format!(r"{by}{own}\to {own}"),
    }
}

/// One row less so many times another.
fn away(row: usize, by: Q, other: usize, style: Style) -> String {
    let (own, other) = (name(row, style), name(other, style));
    let sign = if by.top < 0 { "+" } else { "-" };
    let size = Q { top: by.top.abs(), low: by.low };
    let size = (size != Q::ONE).then(|| write::tex(&Node::number(size, false), style));
    match style {
        Style::European => {
            let size = size.map_or(String::new(), |size| format!(r"{size}\cdot "));
            format!("{own}{sign}{size}{other}")
        }
        Style::American => format!(r"{own}{sign}{}{other}\to {own}", size.unwrap_or_default()),
    }
}

/// Takes so many times one row from another.
fn take(rows: &mut Numbers, from: usize, by: Q, row: usize) -> Option<()> {
    for j in 0..rows[from].len() {
        let less = rows[row][j].times(by)?.minus();
        rows[from][j] = rows[from][j].plus(less)?;
    }
    Some(())
}

/// The row to go on with: one that begins with a one saves the most fractions.
fn best(rows: &Numbers, at: usize, column: usize) -> Option<usize> {
    let below = || at..rows.len();
    let one = below().find(|&row| rows[row][column] == Q::ONE || rows[row][column] == Q::ONE.minus());
    one.or_else(|| below().find(|&row| rows[row][column] != Q::ZERO))
}

/// Brings the rows down to steps that begin with a one, with only zeros above and below it. Tells in
/// which columns they begin.
fn reduced(
    rows: &mut Numbers,
    columns: usize,
    style: Style,
    show: &mut dyn FnMut(&Numbers, String, &str),
) -> Result<Vec<usize>, Stuck> {
    let large = || -> Stuck { label(LARGE).into() };
    let mut steps = Vec::new();
    for column in 0..columns {
        let at = steps.len();
        let Some(from) = best(rows, at, column) else { continue };
        if from != at {
            rows.swap(from, at);
            show(rows, exchange(at, from, style), tr!("solve.matrix.the_order_of_rows"));
        }
        let first = rows[at][column];
        if first != Q::ONE {
            let by = Q::ONE.over(first).ok_or_else(large)?;
            for q in &mut rows[at] {
                *q = q.times(by).ok_or_else(large)?;
            }
            show(rows, scale(at, by, style), tr!("solve.matrix.begin_with_a_one"));
        }
        let mut done = Vec::new();
        for row in 0..rows.len() {
            let by = rows[row][column];
            if row != at && by != Q::ZERO {
                take(rows, row, by, at).ok_or_else(large)?;
                done.push(away(row, by, at, style));
            }
        }
        if !done.is_empty() {
            show(rows, done.join(r",\; "), tr!("solve.matrix.zeros_above_and_below"));
        }
        steps.push(column);
        if steps.len() == rows.len() {
            break;
        }
    }
    Ok(steps)
}

/// The same with every step in the story.
pub(super) fn shown(
    story: &mut Story,
    rows: &mut Numbers,
    columns: usize,
    bar: Option<usize>,
) -> Result<Vec<usize>, Stuck> {
    let style = story.style;
    reduced(rows, columns, style, &mut |rows, steps, why| {
        let after = written(rows, Fence::Round, bar);
        story.add(after, Vec::new(), tr!("solve.matrix.row_steps", steps = steps), why);
    })
}

pub(super) fn reduce(story: &mut Story, cells: &Cells) -> Result<End, Stuck> {
    let bar = match &story.now.kind {
        Grid(_, bar, _) => *bar,
        _ => None,
    };
    let mut rows = numbers(cells).ok_or_else(unknown)?;
    let columns = rows[0].len();
    shown(story, &mut rows, bar.unwrap_or(columns), bar)?;
    Ok(End::Done(None))
}

fn beside_one(rows: Numbers) -> Numbers {
    let many = rows.len();
    let one = |i: usize| (0..many).map(move |j| Q::whole(i128::from(i == j)));
    rows.into_iter().enumerate().map(|(i, row)| row.into_iter().chain(one(i)).collect()).collect()
}

pub(super) fn inverse(story: &mut Story, cells: &Cells) -> Result<End, Stuck> {
    let mut rows = beside_one(numbers(cells).ok_or_else(unknown)?);
    let many = rows.len();
    story.add(
        written(&rows, Fence::Round, Some(many)),
        Vec::new(),
        tr!("solve.matrix.write_ones_beside_it"),
        tr!("solve.matrix.the_same_steps_on_both"),
    );
    if shown(story, &mut rows, many, Some(many))?.len() < many {
        return Ok(End::Never(tr!("solve.matrix.there_is_no_inverse").into()));
    }
    let right: Numbers = rows.iter().map(|row| row[many..].to_vec()).collect();
    story.add(
        written(&right, Fence::Round, None),
        Vec::new(),
        tr!("solve.matrix.the_inverse_is_on_the_right"),
        tr!("solve.matrix.the_steps_undo_the_matrix"),
    );
    Ok(End::Done(None))
}

pub(super) fn inverse_of(cells: &Cells) -> Result<Option<Node>, Stuck> {
    let mut rows = beside_one(numbers(cells).ok_or_else(unknown)?);
    let many = rows.len();
    let steps = reduced(&mut rows, many, Style::American, &mut |_, _, _| {})?;
    let right: Numbers = rows.iter().map(|row| row[many..].to_vec()).collect();
    Ok((steps.len() == many).then(|| written(&right, Fence::Round, None)))
}

/// The determinant of many rows, which only has zeros below its diagonal in the end.
pub(super) fn triangle(story: &mut Story, cells: &Cells) -> Result<End, Stuck> {
    let large = || -> Stuck { label(LARGE).into() };
    let style = story.style;
    let mut rows = numbers(cells).ok_or_else(unknown)?;
    let mut minus = false;
    let mut show = |rows: &Numbers, minus: bool, steps: String, why: &str| {
        let bars = written(rows, Fence::Bars, None);
        let after = if minus { bars.minus() } else { bars };
        story.add(after, Vec::new(), tr!("solve.matrix.row_steps", steps = steps), why);
    };
    for at in 0..rows.len() {
        let Some(from) = best(&rows, at, at) else {
            story.add(
                Node::whole(0),
                Vec::new(),
                tr!("solve.matrix.multiply_the_diagonal"),
                tr!("solve.matrix.a_zero_on_the_diagonal"),
            );
            return Ok(End::Done(None));
        };
        if from != at {
            rows.swap(from, at);
            minus = !minus;
            show(&rows, minus, exchange(at, from, style), tr!("solve.matrix.swapping_turns_the_sign"));
        }
        let mut done = Vec::new();
        for row in at + 1..rows.len() {
            let by = rows[row][at].over(rows[at][at]).ok_or_else(large)?;
            if by != Q::ZERO {
                take(&mut rows, row, by, at).ok_or_else(large)?;
                done.push(away(row, by, at, style));
            }
        }
        if !done.is_empty() {
            show(&rows, minus, done.join(r",\; "), tr!("solve.matrix.steps_keep_the_determinant"));
        }
    }
    let all = (0..rows.len()).map(|i| Node::number(rows[i][i], false)).collect();
    let all = Node::product(all);
    story.add(
        if minus { Node::new(Neg(Box::new(all))) } else { all },
        Vec::new(),
        tr!("solve.matrix.multiply_the_diagonal"),
        tr!("solve.matrix.only_the_diagonal_counts"),
    );
    story.simplify()?;
    Ok(End::Done(None))
}

pub(super) fn determinant(cells: &Cells, style: Style) -> Result<Node, Stuck> {
    let mut own = Story::new(&Node::new(Grid(Fence::Bars, None, cells.clone())), style);
    triangle(&mut own, cells)?;
    Ok(own.now)
}

/// Vectors that a matrix turns into nothing, in whole numbers, from its rows brought down to steps.
pub(super) fn kernel(rows: &Numbers, steps: &[usize]) -> Option<Numbers> {
    let many = rows[0].len();
    let free = (0..many).filter(|column| !steps.contains(column));
    free.map(|column| {
        let mut all = vec![Q::ZERO; many];
        all[column] = Q::ONE;
        for (row, &step) in steps.iter().enumerate() {
            all[step] = rows[row][column].minus();
        }
        let low = all.iter().try_fold(1i128, |low, q| {
            Q::new(low, q.low).and_then(|share| low.checked_mul(share.low))
        })?;
        let all: Option<Vec<Q>> = all.into_iter().map(|q| q.times(Q::whole(low))).collect();
        all
    })
    .collect()
}
