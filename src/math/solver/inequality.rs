//! Inequalities that are more than a line: finds the points where they can change, and tries a
//! number from every part between them.

use super::check::{found, holds};
use super::clear::{Fit, fit};
use super::equation::{either, is, is_equal, solve};
use super::node::Kind::*;
use super::node::{Joint, Node, Q, Sign};
use super::simplify::Stuck;
use super::{End, Story, UNKNOWN};
use crate::interface::i18n::label;

/// What has to be zero where one side begins or stops to have a value.
fn edges(node: &Node, name: &str, all: &mut Vec<Node>) {
    let edge = match &node.kind {
        Div(_, low) | Ratio(_, low) => Some(low),
        Pow(base, times) if times.plain().is_some_and(|q| q.top < 0) => Some(base),
        Root(inside, index) if index % 2 == 0 => Some(inside),
        Call("ln" | "log", inside) | Log(_, inside) => Some(inside),
        _ => None,
    };
    if let Some(edge) = edge.filter(|edge| edge.has(name))
        && !all.iter().any(|own| own.key() == edge.key())
    {
        all.push((**edge).clone());
    }
    for part in node.parts() {
        edges(part, name, all);
    }
}

/// A number between two others that is as short as possible.
fn between(low: f64, high: f64) -> Option<Q> {
    let fits = |q: &Q| low < q.value() && q.value() < high;
    if fits(&Q::ZERO) {
        return Some(Q::ZERO);
    }
    if low.abs().min(high.abs()) > 1e9 {
        return None;
    }
    match (low.is_finite(), high.is_finite()) {
        (false, _) => Some(Q::whole(high.floor() as i128 - 1)),
        (_, false) => Some(Q::whole(low.ceil() as i128 + 1)),
        _ => (0..7).find_map(|digits| {
            let by = 10i128.pow(digits);
            let near = ((low + high) / 2.0 * by as f64).round() as i128;
            Q::new(near, by).filter(fits)
        }),
    }
}

pub(super) fn inequality(story: &mut Story, name: &str) -> Result<End, Stuck> {
    story.deeper()?;
    let style = story.style;
    let problem = story.now.clone();
    // These begin again and again, with nothing in between where they have no value.
    if problem.any(&|node| matches!(node.kind, Call("tan" | "cot" | "sec" | "csc", _))) {
        return Err(label(UNKNOWN).into());
    }
    let (_, left, right) = problem.sides().ok_or(label(UNKNOWN))?;
    story.add(
        is_equal(left.clone(), right.clone()),
        Vec::new(),
        tr!("solve.sign.find_where_equal"),
        tr!("solve.sign.it_can_only_change_there"),
    );
    let mut nodes = match solve(story, name)? {
        End::Done(_) => found(&story.now).ok_or(label(UNKNOWN))?,
        End::Never(_) => Vec::new(),
        End::Always(_) => return Err(label(UNKNOWN).into()),
    };
    let mut open = Vec::new();
    edges(&problem, name, &mut open);
    for edge in open {
        let mut own = Story::new(&is_equal(edge, Node::whole(0)), style);
        own.deep = story.deep;
        match solve(&mut own, name)? {
            End::Done(_) => nodes.extend(found(&own.now).ok_or(label(UNKNOWN))?),
            End::Never(_) => {}
            End::Always(_) => return Err(label(UNKNOWN).into()),
        }
    }
    let mut points: Vec<(f64, Node)> = Vec::new();
    for node in nodes {
        let x = node.value(&|_| None).filter(|x| x.is_finite());
        points.push((x.ok_or(label(UNKNOWN))?, node));
    }
    points.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    points.dedup_by(|(a, _), (b, _)| (*a - *b).abs() < 1e-9 * (1.0 + b.abs()));

    let mut tests = Vec::new();
    // Whether it is true in every part, and at every point after it.
    let mut parts = Vec::new();
    let mut ends = Vec::new();
    for i in 0..=points.len() {
        let low = i.checked_sub(1).map_or(f64::NEG_INFINITY, |i| points[i].0);
        let high = points.get(i).map_or(f64::INFINITY, |(x, _)| *x);
        let test = between(low, high).ok_or(label(UNKNOWN))?;
        let x = test.value();
        let true_here = holds(&problem, &|own| (own == name).then_some(x)) == Some(true);
        let point = story.tex(&is(name, Node::number(test, true)));
        tests.push(if true_here {
            tr!("solve.sign.fits", point = point)
        } else {
            tr!("solve.sign.fits_not", point = point)
        });
        parts.push(true_here);
        if let Some((x, _)) = points.get(i) {
            let own = fit(&problem, name, *x).ok_or(label(UNKNOWN))?;
            ends.push(matches!(own, Fit::Yes));
        }
    }
    let tests = tests.join(" ");

    let node = |i: usize| points[i].1.clone();
    let letter = || Node::var(name);
    let sign = |with: bool| if with { Sign::Most } else { Sign::Less };
    // From where to where, and whether the ends belong to it.
    type Edge = Option<(usize, bool)>;
    let written = |low: Edge, high: Edge| match (low, high) {
        (None, None) => None,
        (Some((i, _)), Some((j, _))) if i == j => Some(is(name, node(i))),
        (Some((i, with)), None) => Some(Node::rel(sign(with).turned(), letter(), node(i))),
        (None, Some((i, with))) => Some(Node::rel(sign(with), letter(), node(i))),
        (Some((i, first)), Some((j, last))) => {
            let low = Node::rel(sign(first), node(i), letter());
            let high = Node::rel(sign(last), letter(), node(j));
            Some(Node::new(List(Joint::Between, vec![low, high])))
        }
    };
    let mut spans: Vec<(Edge, Edge)> = Vec::new();
    let mut from: Option<Edge> = None;
    for (i, part) in parts.iter().enumerate() {
        let before = i.checked_sub(1);
        if *part {
            from.get_or_insert(before.map(|i| (i, false)));
        } else if let Some(low) = from.take() {
            spans.push((low, before.map(|i| (i, true))));
        }
        match ends.get(i) {
            Some(true) => _ = from.get_or_insert(Some((i, true))),
            Some(false) => {
                if let Some(low) = from.take() {
                    spans.push((low, Some((i, false))));
                }
            }
            None => {}
        }
    }
    if let Some(low) = from {
        spans.push((low, None));
    }
    if spans.is_empty() {
        return Ok(End::Never(tr!("solve.clear.no_solution_why", why = tests)));
    }
    let lines: Option<Vec<Node>> = spans.into_iter().map(|(a, b)| written(a, b)).collect();
    let Some(lines) = lines else {
        return Ok(End::Always(tr!("solve.sign.every_number", tests = tests)));
    };
    story.add(
        either(lines, style),
        Vec::new(),
        tr!("solve.sign.test_each_part"),
        tr!("solve.sign.nothing_changes_between", tests = tests),
    );
    Ok(End::Done(None))
}
