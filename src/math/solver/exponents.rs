//! Equations with the letter in an exponent or inside a logarithm.

use super::branch::{fresh, substitute};
use super::clear::Round;
use super::equation::is_equal;
use super::node::Kind::*;
use super::node::{Node, Q, gcd, lcm};
use super::simplify::{Stuck, simple};
use super::term::{Term, powers, sum};
use super::{End, Story, UNKNOWN};
use crate::interface::i18n::label;

fn e() -> Node {
    Node::new(Fixed("e", std::f64::consts::E))
}

/// Which power of `base` gives `of`, if a simple fraction does.
pub(super) fn exponent(base: Q, of: Q) -> Option<Q> {
    if of == Q::ONE {
        return Some(Q::ZERO);
    }
    if base.top <= 0 || of.top <= 0 || base == Q::ONE {
        return None;
    }
    let ratio = of.value().ln() / base.value().ln();
    (1..=6i64).find_map(|low| {
        let top = (ratio * low as f64).round();
        if top == 0.0 || top.abs() > 60.0 {
            return None;
        }
        let same = base.power(top as i64)? == of.power(low)?;
        same.then(|| Q::new(top as i128, low.into())).flatten()
    })
}

/// The base of a logarithm and what is inside it.
pub(super) fn logged(node: &Node) -> Option<(Node, &Node)> {
    match &node.kind {
        Call("ln", inside) => Some((e(), inside)),
        Call("log", inside) => Some((Node::whole(10), inside)),
        Log(base, inside) => Some(((**base).clone(), inside)),
        _ => None,
    }
}

pub(super) fn logarithm(base: &Node, inside: Node) -> Node {
    let inside = Box::new(inside);
    Node::new(match &base.kind {
        Fixed("e", _) => Call("ln", inside),
        _ if base.plain() == Some(Q::whole(10)) => Call("log", inside),
        _ => Log(Box::new(base.clone()), inside),
    })
}

/// What is left on one side when everything else goes to the other: `to - from`.
fn moved(to: &[Node], from: &[Node]) -> Node {
    let away = from.iter().map(|term| term.clone().minus());
    Node::sum(to.iter().cloned().chain(away).collect())
}

/// Puts logarithms together and undoes the one that is left.
pub(super) fn logarithms(story: &mut Story, name: &str) -> Result<Round, Stuck> {
    fn first(node: &Node, name: &str) -> Option<Node> {
        match logged(node) {
            Some((base, inside)) if inside.has(name) => Some(base),
            _ => node.parts().into_iter().find_map(|part| first(part, name)),
        }
    }
    let line = story.now.clone();
    let (Some((_, left, right)), Some(base)) = (line.sides(), first(&line, name)) else {
        return Ok(Round::None);
    };
    if base.has(name) {
        return Ok(Round::None);
    }
    let key = base.key();
    // How often each is there, by the side it is on, and all that is no logarithm.
    let mut logs: [Vec<(Q, Node)>; 2] = [Vec::new(), Vec::new()];
    let mut rest: [Vec<Node>; 2] = [Vec::new(), Vec::new()];
    for (i, side) in [left, right].into_iter().enumerate() {
        for node in side.terms().into_iter().filter(|term| !term.is_zero()) {
            let term = Term::of(&node).ok_or(label(UNKNOWN))?;
            let own = match &term.bases[..] {
                [(base, 1)] => logged(base).filter(|(base, _)| base.key() == key),
                _ => None,
            };
            match own {
                Some((_, inside)) => logs[i].push((term.count, inside.clone())),
                None if node.has(name) => return Ok(Round::None),
                None => rest[i].push(node),
            }
        }
    }
    let many = logs[0].len() + logs[1].len();
    if many > 1 && !logs.iter().flatten().all(|(count, _)| count.is_whole()) {
        return Ok(Round::None);
    }
    // A sum of logarithms is one of a product, and a difference one of a fraction.
    let joined = |all: &[(Q, Node)]| {
        let part = |above: bool| {
            let own = all.iter().filter(|(count, _)| (count.top > 0) == above);
            let factors = own.map(|(count, inside)| match count.top.abs() {
                1 => inside.clone(),
                times => Node::power(inside.clone(), Node::whole(times)),
            });
            Node::product(factors.collect())
        };
        if all.iter().all(|(count, _)| count.top > 0) {
            part(true)
        } else {
            Node::over(part(true), part(false))
        }
    };
    let shown = story.tex(&base);
    if rest.iter().all(Vec::is_empty) && logs.iter().all(|side| !side.is_empty()) {
        let [a, b] = [joined(&logs[0]), joined(&logs[1])];
        story.add(
            is_equal(logarithm(&base, a.clone()), logarithm(&base, b.clone())),
            Vec::new(),
            tr!("solve.exponents.put_the_logarithms_together"),
            tr!("solve.exponents.logarithm_laws"),
        );
        story.add(
            is_equal(a, b),
            Vec::new(),
            tr!("solve.exponents.take_away_the_logarithms"),
            tr!("solve.exponents.if_logarithms_are_equal"),
        );
    } else {
        let far = moved(&rest[1], &rest[0]);
        let [mut all, over] = logs;
        all.extend(over.into_iter().map(|(count, inside)| (count.minus(), inside)));
        let (inside, far, what, why) = if let [(count, inside)] = &all[..] {
            (
                inside.clone(),
                Node::over(far, Node::number(*count, false)),
                tr!("solve.exponents.get_the_logarithm_alone"),
                tr!("solve.clear.then_a_power_can_undo_it"),
            )
        } else {
            (
                joined(&all),
                far,
                tr!("solve.exponents.put_the_logarithms_together"),
                tr!("solve.exponents.logarithm_laws"),
            )
        };
        let far = simple(&far, story.style)?;
        story.add(
            is_equal(logarithm(&base, inside.clone()), far.clone()),
            Vec::new(),
            what,
            why,
        );
        story.add(
            is_equal(inside, Node::power(base, far)),
            Vec::new(),
            tr!("solve.exponents.undo_the_logarithm"),
            tr!("solve.exponents.the_logarithm_asks", base = shown),
        );
    }
    story.work_out(
        tr!("solve.equation.work_it_out"),
        tr!("solve.equation.what_is_left_is_plain_arithmetic"),
    )?;
    Ok(Round::Done)
}

/// A term with the letter in an exponent.
struct Power {
    side: usize,
    /// What it is multiplied with.
    rest: Term,
    base: Node,
    up: Node,
}

impl Power {
    fn node(&self) -> Node {
        Node::power(self.base.clone(), self.up.clone())
    }
}

/// Gets the letter down from exponents.
pub(super) fn exponents(story: &mut Story, name: &str) -> Result<Round, Stuck> {
    let line = story.now.clone();
    let Some((_, left, right)) = line.sides() else {
        return Ok(Round::None);
    };
    let mut all: Vec<Power> = Vec::new();
    let mut others: [Vec<Node>; 2] = [Vec::new(), Vec::new()];
    for (side, node) in [left, right].into_iter().enumerate() {
        for node in node.terms().into_iter().filter(|term| !term.is_zero()) {
            if !node.has(name) {
                others[side].push(node);
                continue;
            }
            let mut rest = Term::of(&node).ok_or(label(UNKNOWN))?;
            let (own, still): (Vec<_>, Vec<_>) =
                (rest.bases.into_iter()).partition(|(base, _)| base.has(name));
            rest.bases = still;
            let [(own, times)] = &own[..] else {
                return Ok(Round::None);
            };
            let Pow(base, up) = &own.kind else {
                return Ok(Round::None);
            };
            // Only what is above zero has a power for every number.
            let fits = base.plain().is_none_or(|q| q.top > 0 && q != Q::ONE);
            if base.has(name) || !fits {
                return Ok(Round::None);
            }
            let up = match times {
                1 => (**up).clone(),
                _ => Node::product(vec![Node::whole((*times).into()), (**up).clone()]),
            };
            all.push(Power {
                side,
                rest,
                base: (**base).clone(),
                up,
            });
        }
    }
    let alone = others.iter().all(Vec::is_empty);
    match &all[..] {
        [] => Ok(Round::None),
        [one] => single(story, one, &others),
        [a, b] if alone && a.rest.bases.is_empty() && b.rest.bases.is_empty() => {
            pair(story, a, b)
        }
        _ => several(story, name, &all, others),
    }
}

fn never(story: &Story, base: &Node) -> Round {
    let base = story.tex(base);
    Round::End(End::Never(tr!("solve.exponents.a_power_is_never", base = base)))
}

/// `a^u = v`.
fn single(story: &mut Story, one: &Power, others: &[Vec<Node>; 2]) -> Result<Round, Stuck> {
    let far = moved(&others[1 - one.side], &others[one.side]);
    let far = simple(&Node::over(far, one.rest.node()), story.style)?;
    story.add(
        is_equal(one.node(), far.clone()),
        Vec::new(),
        tr!("solve.exponents.get_the_power_alone"),
        tr!("solve.exponents.then_we_can_get_at_it"),
    );
    let value = far.plain();
    if value.is_some_and(|q| q.top <= 0) {
        return Ok(never(story, &one.base));
    }
    let shown = story.tex(&one.base);
    let exact = match (one.base.plain(), value) {
        (_, Some(Q::ONE)) => Some(Q::ZERO),
        (Some(base), Some(value)) => exponent(base, value),
        _ => None,
    };
    if let Some(times) = exact {
        let times = Node::number(times, false);
        same(story, one, times);
    } else {
        story.add(
            is_equal(one.up.clone(), logarithm(&one.base, far)),
            Vec::new(),
            tr!("solve.exponents.take_the_logarithm"),
            tr!("solve.exponents.the_logarithm_asks", base = shown),
        );
    }
    story.work_out(
        tr!("solve.equation.work_it_out"),
        tr!("solve.equation.what_is_left_is_plain_arithmetic"),
    )?;
    Ok(Round::Done)
}

/// Goes on with the exponents alone, the other side being the same base to the power of `times`.
fn same(story: &mut Story, one: &Power, times: Node) {
    let base = story.tex(&one.base);
    let why = tr!("solve.exponents.equal_powers");
    story.add(
        is_equal(one.node(), Node::power(one.base.clone(), times.clone())),
        Vec::new(),
        tr!("solve.exponents.write_as_powers", base = base),
        why,
    );
    story.add(
        is_equal(one.up.clone(), times),
        Vec::new(),
        tr!("solve.exponents.compare_the_exponents"),
        why,
    );
}

/// `a^u = q b^w`.
fn pair(story: &mut Story, a: &Power, b: &Power) -> Result<Round, Stuck> {
    let count = if a.side == b.side {
        b.rest.count.minus()
    } else {
        b.rest.count
    };
    let count = count.over(a.rest.count).ok_or(label(UNKNOWN))?;
    if count.top <= 0 {
        return Ok(never(story, &a.base));
    }
    let mut far = vec![b.node()];
    if count != Q::ONE {
        far.insert(0, Node::number(count, false));
    }
    story.add(
        is_equal(a.node(), Node::product(far)),
        Vec::new(),
        tr!("solve.exponents.get_the_power_alone"),
        tr!("solve.exponents.then_we_can_get_at_it"),
    );
    let by = if a.base.key() == b.base.key() {
        Some(Q::ONE)
    } else {
        let bases = a.base.plain().zip(b.base.plain());
        bases.and_then(|(a, b)| exponent(a, b))
    };
    match by.filter(|_| count == Q::ONE) {
        Some(Q::ONE) => same(story, a, b.up.clone()),
        Some(by) => {
            let times = Node::product(vec![Node::number(by, false), b.up.clone()]);
            same(story, a, times);
        }
        None => {
            let ln = |node: Node| logarithm(&e(), node);
            let down = |one: &Power| Node::product(vec![one.up.clone(), ln(one.base.clone())]);
            let mut far = vec![down(b)];
            if count != Q::ONE {
                far.insert(0, ln(Node::number(count, false)));
            }
            story.add(
                is_equal(down(a), Node::sum(far)),
                Vec::new(),
                tr!("solve.exponents.take_the_logarithm"),
                tr!("solve.exponents.the_exponent_comes_down"),
            );
        }
    }
    story.work_out(
        tr!("solve.equation.work_it_out"),
        tr!("solve.equation.what_is_left_is_plain_arithmetic"),
    )?;
    Ok(Round::Done)
}

/// Finds a power that all of them are powers of, and puts a letter in its place.
fn several(
    story: &mut Story,
    name: &str,
    all: &[Power],
    others: [Vec<Node>; 2],
) -> Result<Round, Stuck> {
    if story.now.letters().len() > 1 {
        return Ok(Round::None);
    }
    // The smallest base leaves the shortest exponents.
    let size = |one: &&Power| one.base.value(&|_| None).unwrap_or(f64::INFINITY);
    let Some(least) = all.iter().min_by(|a, b| size(a).total_cmp(&size(b))) else {
        return Ok(Round::None);
    };
    let base = &least.base;
    // How often the letter is in every exponent, all of them being for the first base, and what the
    // numbers next to the letter make.
    let read = |one: &Power| -> Option<(Q, Term)> {
        let by = if one.base.key() == base.key() {
            Q::ONE
        } else {
            exponent(base.plain()?, one.base.plain()?)?
        };
        let line = powers(&one.up, name)?;
        let [still, moves] = line[..] else { return None };
        let count = if still == Q::ZERO {
            Q::ONE
        } else {
            let times = i64::try_from(still.top).ok().filter(|_| still.is_whole())?;
            one.base.plain().filter(|_| times.abs() <= 60)?.power(times)?
        };
        let rest = one.rest.with(one.rest.count.times(count)?);
        Some((moves.times(by)?, rest))
    };
    let Some(read) = all.iter().map(read).collect::<Option<Vec<_>>>() else {
        return Ok(Round::None);
    };
    let low = read.iter().fold(1, |low, (q, _)| lcm(low, q.low));
    if low > 1_000 {
        return Ok(Round::None);
    }
    let top = read.iter().fold(0, |top, (q, _)| gcd(top, q.top * (low / q.low)));
    let step = Q::new(top, low).ok_or(label(UNKNOWN))?;
    let own = fresh(&story.now);
    let mut sides = others;
    for (one, (times, rest)) in all.iter().zip(read) {
        let times = times.over(step).filter(|q| q.is_whole() && q.top.abs() <= 6);
        let Some(times) = times else {
            return Ok(Round::None);
        };
        let mut term = rest;
        term.bases.push((Node::var(&*own), times.top as i64));
        sides[one.side].push(term.node());
    }
    let [left, right] = sides.map(Node::sum);
    let unit = Node::power(base.clone(), sum(&[Q::ZERO, step], name, false));
    substitute(story, name, &unit, &own, is_equal(left, right)).map(Round::End)
}
