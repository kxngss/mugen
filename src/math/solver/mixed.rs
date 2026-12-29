//! Equations that are put together from derivatives, integrals, limits, long sums and imaginary
//! numbers. No rule solves these, so their sides are worked out as numbers.

use super::check;
use super::equation::{answers, is, is_equal, solve};
use super::near::{gap, search};
use super::node::Kind::*;
use super::node::{Joint, Node, Q, Sign};
use super::series::rounded;
use super::simplify::{Stuck, anew, simple};
use super::write::decimal;
use super::{End, Story, Style, Task, UNKNOWN};
use crate::interface::i18n::label;

/// How far from zero answers are tried.
const REACH: f64 = 100.0;

/// Whether there is something in it that is only known by its value.
pub(super) fn is_large(node: &Node) -> bool {
    node.any(&|node| matches!(node.kind, Slope(..) | Area(..) | Sum(..) | Limit(..)))
}

/// Whether the `i` in it is the root of -1 and no letter, which it is in an exponent of e.
pub(super) fn is_imaginary(node: &Node) -> bool {
    node.any(&|node| {
        matches!(&node.kind, Pow(base, up) if matches!(base.kind, Fixed("e", _)) && up.has("i"))
    })
}

/// The real part and what is multiplied with i. Nothing stands for zero.
type Parts = (Option<Node>, Option<Node>);

fn product(a: &Option<Node>, b: &Option<Node>) -> Option<Node> {
    let mut all = Vec::new();
    for one in [a.as_ref()?, b.as_ref()?] {
        match &one.kind {
            Mul(factors) => all.extend(factors.iter().map(anew)),
            _ if one.plain() == Some(Q::ONE) => {}
            _ => all.push(anew(one)),
        }
    }
    Some(Node::product(all))
}

fn sum(all: impl IntoIterator<Item = Option<Node>>, style: Style) -> Result<Option<Node>, Stuck> {
    let all: Vec<Node> = all.into_iter().flatten().collect();
    // What has a value of its own kind only stays the way it is written.
    let node = Node::sum(all);
    let node = if is_large(&node) { node } else { simple(&node, style)? };
    Ok((!node.is_zero()).then_some(node))
}

fn split(node: &Node, style: Style) -> Result<Parts, Stuck> {
    let unknown = || Stuck::from(label(UNKNOWN));
    let multiplied = |a: &Parts, b: &Parts| -> Result<Parts, Stuck> {
        let minus = product(&a.1, &b.1).map(Node::minus);
        Ok((
            sum([product(&a.0, &b.0), minus], style)?,
            sum([product(&a.0, &b.1), product(&a.1, &b.0)], style)?,
        ))
    };
    if !node.has("i") {
        return Ok(((!node.is_zero()).then(|| node.clone()), None));
    }
    Ok(match &node.kind {
        Var(_) => (None, Some(Node::whole(1))),
        Neg(a) => {
            let (real, other) = split(a, style)?;
            (real.map(Node::minus), other.map(Node::minus))
        }
        Add(terms) => {
            // Only what stands next to an i is worked out, the rest keeps its place.
            let (own, rest): (Vec<Node>, Vec<Node>) =
                terms.iter().cloned().partition(|term| term.has("i"));
            let (mut real, mut other) = (Vec::new(), Vec::new());
            for term in &own {
                let parts = split(term, style)?;
                real.push(parts.0);
                other.push(parts.1);
            }
            let mut all = rest;
            all.extend(real.into_iter().flatten());
            let real = if is_large(&Node::sum(all.clone())) || all.len() > 6 {
                (!all.is_empty()).then(|| Node::sum(all))
            } else {
                sum(all.into_iter().map(Some), style)?
            };
            (real, sum(other, style)?)
        }
        Mul(factors) => {
            let mut all: Parts = (Some(Node::whole(1)), None);
            for factor in factors {
                all = multiplied(&all, &split(factor, style)?)?;
            }
            all
        }
        Div(a, b) if !b.has("i") => {
            let (real, other) = split(a, style)?;
            let over = |top: Node| Node::over(top, anew(b));
            (real.map(over), other.map(over))
        }
        Pow(base, up) if matches!(base.kind, Fixed("e", _)) => {
            let (real, angle) = split(up, style)?;
            let size = Some(match real {
                Some(real) => Node::power(anew(base), real),
                None => Node::whole(1),
            });
            let angle = angle.ok_or_else(unknown)?;
            let wave = |name: &'static str| Some(Node::new(Call(name, Box::new(anew(&angle)))));
            (product(&size, &wave("cos")), product(&size, &wave("sin")))
        }
        Pow(base, up) => {
            let times = up.plain().filter(|q| q.is_whole() && (1..=6).contains(&q.top));
            let times = times.ok_or_else(unknown)?;
            let base = split(base, style)?;
            let mut all = base.clone();
            for _ in 1..times.top {
                all = multiplied(&all, &base)?;
            }
            all
        }
        _ => return Err(unknown()),
    })
}

pub(super) fn equation(story: &mut Story, name: &str) -> Result<End, Stuck> {
    let unknown = || Stuck::from(label(UNKNOWN));
    let style = story.style;
    let line = story.now.clone();
    let Some((Sign::Equal, left, right)) = line.sides() else {
        return Err(unknown());
    };
    let imaginary = is_imaginary(&line);
    let mut letters = line.letters();
    letters.retain(|own| !(imaginary && own == "i"));
    if letters != [name] {
        return Err(unknown());
    }
    if !imaginary {
        let none = || tr!("solve.mixed.none_found", reach = super::near::LARGE_REACH);
        return search(story, name).ok_or_else(none);
    }
    let (left, right) = (split(left, style)?, split(right, style)?);
    let zero = |node: Option<Node>| node.unwrap_or_else(|| Node::whole(0));
    let real = is_equal(zero(left.0), zero(right.0));
    let other = sum([left.1, right.1.map(Node::minus)], style)?;
    let Some(other) = other else {
        story.add(
            real,
            Vec::new(),
            tr!("solve.mixed.write_without_i"),
            tr!("solve.mixed.powers_with_i"),
        );
        return solve(story, name);
    };
    let other = is_equal(other, Node::whole(0));
    story.add(
        Node::new(List(Joint::Stack, vec![real.clone(), other.clone()])),
        Vec::new(),
        tr!("solve.mixed.compare_both_parts"),
        tr!("solve.mixed.powers_with_i"),
    );
    story.add(
        other.clone(),
        Vec::new(),
        tr!("solve.mixed.begin_with_the_part_of_i"),
        tr!("solve.mixed.only_these_can_fit"),
    );
    let mut own = Story::new(&other, style);
    own.deep = 1;
    let end = solve(&mut own, name)?;
    if check::fits(&other, &Task::Solve(name.into()), &own, &end) != Some(true) {
        return Err(unknown());
    }
    let values = match &end {
        End::Done(_) => check::found(&own.now).ok_or_else(unknown)?,
        End::Never(_) => Vec::new(),
        End::Always(_) => return Err(unknown()),
    };
    for change in own.all {
        story.push(change);
    }
    if let End::Never(why) = end {
        return Ok(End::Never(why));
    }

    // Every number that is left, and what it is written like.
    let mut all: Vec<(f64, Node)> = Vec::new();
    for value in &values {
        let Some(again) = value.letters().pop() else {
            all.push((value.value(&|_| None).ok_or_else(unknown)?, value.clone()));
            continue;
        };
        let key = Node::var(&*again).key();
        for round in -400..=400 {
            let x = value.value(&|_| Some(f64::from(round))).ok_or_else(unknown)?;
            if x.abs() <= REACH {
                all.push((x, super::branch::put(value, &key, &Node::whole(round.into()))));
            }
        }
    }
    all.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    all.dedup_by(|(a, _), (b, _)| (*a - *b).abs() < 1e-9);
    let endless = values.iter().any(|value| !value.letters().is_empty());
    let mut tests = Vec::new();
    let mut kept = Vec::new();
    // Whether numbers further out may have a value as well.
    let mut open = false;
    let mut many = 0;
    for (x, node) in &all {
        if gap(&real, name, *x).is_none() {
            continue;
        }
        many += 1;
        open |= endless && x.abs() > REACH / 2.0;
        let fits = check::holds(&real, &|own| (own == name).then_some(*x)) == Some(true);
        let node = simple(node, style)?;
        if fits {
            kept.push(node.clone());
        }
        if tests.len() < 6 {
            let side = |node: &Node| {
                let value = node.value(&|own| (own == name).then_some(*x))?;
                Some(decimal(rounded(value)?, style))
            };
            let (_, left, right) = real.sides().ok_or_else(unknown)?;
            let point = story.tex(&is(name, node));
            if let (Some(left), Some(right)) = (side(left), side(right)) {
                let test =
                    tr!("solve.mixed.sides_are", point = point, left = left, right = right);
                tests.push(test);
            }
        }
    }
    // Without a single value it is more likely that something in it is not understood.
    if many == 0 {
        return Err(unknown());
    }
    if many <= 6 && many < all.len() {
        tests.push(tr!("solve.mixed.no_value_elsewhere").into());
    }
    let tests = tests.join(" ");
    let far = || tr!("solve.mixed.none_found", reach = REACH);
    if kept.is_empty() {
        return Ok(End::Never(match open {
            true => far(),
            false => tr!("solve.clear.no_solution_why", why = tests),
        }));
    }
    story.add(
        answers(name, kept, style),
        Vec::new(),
        tr!("solve.mixed.try_what_is_left"),
        tests,
    );
    Ok(End::Done(open.then(|| tr!("solve.near.rounded", reach = REACH))))
}

/// The value of a term without letters, rounded.
pub(super) fn value(story: &mut Story) -> Result<End, Stuck> {
    let value = story.now.value(&|_| None).filter(|value| value.is_finite());
    let value = value.and_then(rounded).ok_or(label(UNKNOWN))?;
    story.add(
        Node::number(value, true),
        Vec::new(),
        tr!("solve.mixed.work_out_the_value"),
        tr!("solve.mixed.worked_out_as_numbers"),
    );
    Ok(End::Done(Some(tr!("solve.mixed.four_decimals").into())))
}
