//! Looks for numbers that solve an equation by trying them, for when no rule gets the letter alone.

use super::check::holds;
use super::equation::either;
use super::mixed::is_large;
use super::node::Kind::*;
use super::node::{Node, Q, Sign};
use super::{End, Story, Style};

/// How far from zero answers are looked for.
const REACH: f64 = 100.0;
/// The same where a value takes long to work out.
pub(super) const LARGE_REACH: f64 = 20.0;
/// With more answers than this there are most likely endlessly many.
const MOST: usize = 6;
/// Half of the last decimal of an answer, and a bit for how the computer counts.
const ROUNDED: f64 = 0.000_06;

/// How much larger the left side is. Exactly zero if only rounding is in between.
pub(super) fn gap(line: &Node, name: &str, x: f64) -> Option<f64> {
    let of = |own: &str| (own == name).then_some(x);
    let (_, left, right) = line.sides()?;
    let (a, b) = (left.value(&of)?, right.value(&of)?);
    let gap = a - b;
    if !gap.is_finite() {
        return None;
    }
    if gap.abs() <= 1e-13 * a.abs().max(b.abs()) {
        return Some(0.0);
    }
    Some(gap)
}

/// The numbers up to `reach` away from zero that solve an equation, or nothing if there are more
/// than `most`.
// shortcut: it takes steps of 0.01, or 0.05 where values take long to work out, so two answers closer than that and those where the sides only
// touch are missed. Look at the derivative as well when that matters.
pub(super) fn roots(line: &Node, name: &str, reach: f64, most: usize) -> Option<Vec<f64>> {
    let mut found = Vec::new();
    let mut last: Option<(f64, f64)> = None;
    let parts = if is_large(line) { 20.0 } else { 100.0 };
    let steps = (reach * parts) as i32;
    for i in -steps..=steps {
        let x = f64::from(i) / parts;
        let now = gap(line, name, x).map(|y| (x, y));
        match (last, now) {
            // Both sides are the same for a while, which is no single answer.
            (Some((_, 0.0)), Some((_, 0.0))) => return None,
            (_, Some((x, 0.0))) => found.push(x),
            (Some((low, y)), Some((high, z))) if y * z < 0.0 => {
                found.extend(halved(line, name, low, high, y));
            }
            _ => {}
        }
        if found.len() > most {
            return None;
        }
        last = now;
    }
    Some(found)
}

/// Where the gap is zero between two numbers where it is not on the same side of it.
fn halved(line: &Node, name: &str, mut low: f64, mut high: f64, below: f64) -> Option<f64> {
    for _ in 0..60 {
        let middle = (low + high) / 2.0;
        if gap(line, name, middle)? * below > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    // Where something is divided by zero it changes sides as well.
    let of = |own: &str| (own == name).then_some(high);
    (holds(line, &of) == Some(true)).then_some(high)
}

pub(super) fn search(story: &mut Story, name: &str) -> Option<End> {
    let line = story.now.clone();
    let (Sign::Equal, left, right) = line.sides()? else {
        return None;
    };
    if line.letters() != [name] {
        return None;
    }
    let reach = if is_large(&line) { LARGE_REACH } else { REACH };
    let all = roots(&line, name, reach, MOST)?;
    let turns = |low: f64, high: f64| Some(gap(&line, name, low)? * gap(&line, name, high)? < 0.0);
    // Two short numbers with an answer in between, to show how it is found.
    let (low, high) = all.iter().find_map(|x| {
        let low = ((x - 0.005) * 100.0).floor() / 100.0;
        turns(low, low + 0.02)?.then_some((low, low + 0.02))
    })?;
    if !right.is_zero() {
        let mut terms = left.terms();
        terms.extend(right.terms().into_iter().map(Node::minus));
        story.add(
            Node::rel(Sign::Equal, Node::sum(terms), Node::whole(0)),
            Vec::new(),
            tr!("solve.equation.tidy_up_so_one_side_is_0"),
            tr!("solve.near.then_we_look_for_0"),
        );
    }
    let short = |x: f64, by: i128| Q::new((x * by as f64).round() as i128, by);
    let mut lines = Vec::new();
    for (i, x) in all.iter().enumerate() {
        let value = short(*x, 10_000)?;
        let sign = match gap(&line, name, value.value()) {
            Some(0.0) => Sign::Equal,
            _ => Sign::Near,
        };
        let own = match story.style {
            Style::European if all.len() > 1 => format!("{name}_{{{}}}", i + 1),
            _ => name.into(),
        };
        lines.push(Node::rel(sign, Node::var(own), Node::number(value, true)));
    }
    let tex = |x: f64| Some(story.tex(&Node::number(short(x, 100)?, true)));
    let why = tr!("solve.near.it_changes_between", low = tex(low)?, high = tex(high)?);
    story.add(
        either(lines, story.style),
        Vec::new(),
        tr!("solve.near.close_in_on_it"),
        why,
    );
    Some(End::Done(Some(tr!("solve.near.rounded", reach = reach))))
}

/// Whether an answer was found by trying.
pub(super) fn is_rough(answer: &Node) -> bool {
    answer.any(&|node| matches!(node.kind, Rel(Sign::Near, ..)))
}

/// Whether there is an answer as close to every number as its decimals say.
pub(super) fn right(problem: &Node, name: &str, answer: &Node) -> Option<bool> {
    let lines = match &answer.kind {
        List(_, all) => all.clone(),
        _ => vec![answer.clone()],
    };
    for line in lines {
        let (sign, _, value) = line.sides()?;
        let x = value.value(&|_| None)?;
        let fits = match sign {
            Sign::Near => {
                gap(problem, name, x - ROUNDED)? * gap(problem, name, x + ROUNDED)? <= 0.0
            }
            _ => holds(problem, &|own| (own == name).then_some(x))?,
        };
        if !fits {
            return Some(false);
        }
    }
    Some(true)
}
