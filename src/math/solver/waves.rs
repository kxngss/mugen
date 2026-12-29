//! Equations with the letter inside a sine, a cosine or their relatives, and the angles for which
//! these have an exact value. Angles are in radians.

use super::branch::put;
use super::clear::Round;
use super::equation::{answers, either, is_equal};
use super::node::Kind::*;
use super::node::{Node, Q};
use super::simplify::{Stuck, anew, simple};
use super::term::{Term, line};
use super::{End, Story, UNKNOWN, said};
use crate::interface::i18n::label;

const HALF: Q = Q { top: 1, low: 2 };

/// The functions that can be undone here, with what undoes them.
const BACK: [(&str, &str); 8] = [
    ("sin", "arcsin"),
    ("cos", "arccos"),
    ("tan", "arctan"),
    ("cot", "arccot"),
    ("arcsin", "sin"),
    ("arccos", "cos"),
    ("arctan", "tan"),
    ("arccot", "cot"),
];

fn pi() -> Node {
    Node::new(Fixed(r"\pi", std::f64::consts::PI))
}

/// So many times π.
fn turn(count: Q) -> Node {
    let term = Term {
        count,
        decimal: false,
        bases: vec![(pi(), 1)],
    };
    term.node()
}

/// How many times π something is, if it is nothing but that.
fn turns(node: &Node) -> Option<Q> {
    let term = Term::of(node)?;
    match &term.bases[..] {
        _ if term.count == Q::ZERO => Some(Q::ZERO),
        [(base, 1)] if matches!(base.kind, Fixed(r"\pi", _)) => Some(term.count),
        _ => None,
    }
}

fn root(n: i128, low: i128) -> Node {
    let root = Node::new(Root(Box::new(Node::whole(n)), 2));
    if low == 1 { root } else { Node::over(root, Node::whole(low)) }
}

/// The sine of so many times π.
fn sine(q: Q) -> Option<Node> {
    let q = Q::new(q.top.rem_euclid(2 * q.low), q.low)?;
    if q.top >= q.low {
        return sine(q.plus(Q::ONE.minus())?).map(Node::minus);
    }
    let q = if 2 * q.top > q.low { Q::ONE.plus(q.minus())? } else { q };
    Some(match (q.top, q.low) {
        (0, 1) => Node::whole(0),
        (1, 6) => Node::number(HALF, false),
        (1, 4) => root(2, 2),
        (1, 3) => root(3, 2),
        (1, 2) => Node::whole(1),
        _ => return None,
    })
}

/// The tangent of so many times π.
fn tangent(q: Q) -> Option<Node> {
    let q = Q::new(q.top.rem_euclid(q.low), q.low)?;
    if 2 * q.top > q.low {
        return tangent(Q::ONE.plus(q.minus())?).map(Node::minus);
    }
    Some(match (q.top, q.low) {
        (0, 1) => Node::whole(0),
        (1, 6) => root(3, 3),
        (1, 4) => Node::whole(1),
        (1, 3) => root(3, 1),
        _ => return None,
    })
}

/// The value of a function as a fraction, a root or a part of π, if it has one.
pub(super) fn exact(name: &str, inside: &Node) -> Option<Node> {
    match name {
        "sin" => return sine(turns(inside)?),
        "cos" => return sine(turns(inside)?.plus(HALF)?),
        "tan" => return tangent(turns(inside)?),
        "cot" => return tangent(HALF.plus(turns(inside)?.minus())?),
        _ => {}
    }
    let value = inside.value(&|_| None)?;
    let angle = match name {
        "arcsin" => value.asin(),
        "arccos" => value.acos(),
        "arctan" => value.atan(),
        "arccot" => std::f64::consts::FRAC_PI_2 - value.atan(),
        _ => return None,
    };
    let parts = angle / std::f64::consts::PI * 12.0;
    let near = parts.round();
    ((parts - near).abs() < 1e-12).then(|| Some(turn(Q::new(near as i128, 12)?)))?
}

/// The letter that stands for any whole number in the answer.
fn any(name: &str) -> &'static str {
    if name == "k" { "n" } else { "k" }
}

/// Every different function of the letter in a line.
fn calls(node: &Node, name: &str, all: &mut Vec<Node>) {
    if let Call(own, _) = &node.kind
        && BACK.iter().any(|(known, _)| known == own)
        && node.has(name)
    {
        if !all.iter().any(|other| other.key() == node.key()) {
            all.push(node.clone());
        }
        return;
    }
    for part in node.parts() {
        calls(part, name, all);
    }
}

/// What a function is multiplied with in a term, if the letter is nowhere else in it.
fn beside(term: &Node, call: &Node, name: &str) -> Option<Node> {
    let mut term = Term::of(term)?;
    let key = call.key();
    let mut bases = term.bases.iter();
    let at = bases.position(|(base, times)| *times == 1 && base.key() == key)?;
    term.bases.remove(at);
    let rest = term.node();
    (!rest.has(name)).then_some(rest)
}

pub(super) fn waves(story: &mut Story, name: &str) -> Result<Round, Stuck> {
    let now = story.now.clone();
    let Some((_, left, right)) = now.sides() else {
        return Ok(Round::None);
    };
    let mut all = Vec::new();
    calls(&now, name, &mut all);
    if all.is_empty() || now.letters().len() > 1 {
        return Ok(Round::None);
    }
    // As if all of it were on the left.
    let mut terms = left.terms();
    terms.extend(right.terms().iter().map(|term| anew(term).minus()));
    terms.retain(|term| !term.is_zero());
    match &all[..] {
        [one] => single(story, name, one, &terms),
        _ => identities(story, name, &all, &terms),
    }
}

/// Gets the only function there is alone, and undoes it.
fn single(story: &mut Story, name: &str, call: &Node, terms: &[Node]) -> Result<Round, Stuck> {
    let style = story.style;
    let (mut near, mut far) = (Vec::new(), Vec::new());
    for term in terms {
        if !term.has(name) {
            far.push(term.clone().minus());
        } else if let Some(rest) = beside(term, call, name) {
            near.push(rest);
        } else {
            return Ok(Round::None);
        }
    }
    let near = simple(&Node::sum(near), style)?;
    if near.is_zero() {
        return Ok(Round::None);
    }
    let mut far = Node::sum(far);
    if near.plain() != Some(Q::ONE) {
        far = Node::over(far, near);
    }
    undone(story, name, call, simple(&far, style)?)
}

/// Goes on from `sin(u) = v` to what `u` is.
fn undone(story: &mut Story, name: &str, call: &Node, far: Node) -> Result<Round, Stuck> {
    let style = story.style;
    let Call(own, inside) = &call.kind else {
        return Ok(Round::None);
    };
    let Some(&(_, back)) = BACK.iter().find(|(known, _)| known == own) else {
        return Ok(Round::None);
    };
    let alone = (
        is_equal(anew(call), far.clone()),
        tr!("solve.waves.get_the_function_alone"),
        tr!("solve.waves.then_we_can_undo_it"),
    );
    if own.starts_with("arc") {
        story.add(alone.0, Vec::new(), alone.1, alone.2);
        story.add(
            is_equal((**inside).clone(), Node::new(Call(back, Box::new(far)))),
            Vec::new(),
            tr!("solve.waves.undo_the_function"),
            tr!("solve.waves.it_asks_for_an_angle"),
        );
        story.work_out(
            tr!("solve.equation.work_it_out"),
            tr!("solve.equation.what_is_left_is_plain_arithmetic"),
        )?;
        return Ok(Round::Done);
    }
    let inside = simple(inside, style)?;
    let Some((rate, rest)) = line(&inside, name) else {
        return Ok(Round::None);
    };
    let unknown = || label(UNKNOWN);
    let value = far.value(&|_| None).filter(|value| value.is_finite());
    let value = value.ok_or_else(unknown)?;
    let term = story.tex(call);
    story.add(alone.0, Vec::new(), alone.1, alone.2);
    if matches!(*own, "sin" | "cos") && value.abs() > 1.0 + 1e-12 {
        return Ok(Round::End(End::Never(tr!("solve.waves.never_beyond_1", term = term))));
    }
    let first = exact(back, &far).unwrap_or_else(|| Node::new(Call(back, Box::new(far))));
    // The angles in one round, and after how many times π they come again.
    let (angles, round) = match (*own, turns(&first)) {
        ("sin" | "tan" | "cot", Some(Q::ZERO)) => (vec![first], 1),
        ("sin", Some(q)) if q.top.abs() == 1 && q.low == 2 => (vec![first], 2),
        ("sin", Some(q)) => {
            let second = turn(Q::ONE.plus(q.minus()).ok_or_else(unknown)?);
            (vec![first, second], 2)
        }
        ("sin", None) => {
            let second = Node::sum(vec![pi(), anew(&first).minus()]);
            (vec![first, second], 2)
        }
        ("cos", Some(HALF)) => (vec![first], 1),
        ("cos", Some(Q::ZERO | Q::ONE)) => (vec![first], 2),
        ("cos", _) => {
            let second = anew(&first).minus();
            (vec![first, second], 2)
        }
        _ => (vec![first], 1),
    };
    let again = Term {
        count: Q::whole(round),
        decimal: false,
        bases: vec![(pi(), 1), (Node::var(any(name)), 1)],
    };
    // Something that is zero is left out, unless nothing else is there.
    let and = |angle: Node, more: Node| {
        let mut all = if angle.is_zero() { Vec::new() } else { angle.terms() };
        all.push(more);
        Node::sum(all)
    };
    let by = rate.power(-1).ok_or_else(unknown)?;
    let mut step = again.times(&by).ok_or_else(unknown)?;
    // Every whole number is counted, so the sign before it changes nothing.
    if step.count.top < 0 {
        step.count = step.count.minus();
    }
    let mut lines = Vec::new();
    let mut values = Vec::new();
    for angle in angles {
        let mut own = angle.terms();
        own.extend(rest.iter().map(|term| anew(term).minus()));
        let own: Option<Vec<Node>> = own
            .iter()
            .map(|term| Some(Term::of(term)?.times(&by)?.node()))
            .collect();
        let own = simple(&Node::sum(own.ok_or_else(unknown)?), style)?;
        values.push(and(own, anew(&step.node())));
        lines.push(is_equal(anew(&inside), and(angle, anew(&again.node()))));
    }
    let what = tr!("solve.waves.find_the_angles", term = term);
    let why = match *own {
        "sin" => tr!("solve.waves.sine_repeats"),
        "cos" => tr!("solve.waves.cosine_repeats"),
        _ => tr!("solve.waves.tangent_repeats"),
    };
    let last = answers(name, values, style);
    if matches!(inside.kind, Var(_)) {
        story.add(last, Vec::new(), what, why);
    } else {
        story.add(either(lines, style), Vec::new(), what, why);
        story.add(
            last,
            Vec::new(),
            tr!("solve.solve_for_term", term = said(name)),
            tr!("solve.higher.each_can_be_solved_alone"),
        );
    }
    Ok(Round::End(End::Done(None)))
}

/// Writes several functions as fewer of them.
fn identities(
    story: &mut Story,
    name: &str,
    all: &[Node],
    terms: &[Node],
) -> Result<Round, Stuck> {
    let style = story.style;
    let now = story.now.clone();
    let of = |name: &'static str, inside: &Node| Node::new(Call(name, Box::new(anew(inside))));
    let square = |node: Node| Node::power(node, Node::whole(2));
    let there = |node: &Node| all.iter().any(|own| own.key() == node.key());
    let wave = |node: &Node| match &node.kind {
        Call(own @ ("sin" | "cos"), inside) => Some((*own, (**inside).clone())),
        _ => None,
    };
    let own: Vec<(&Node, &str, Node)> = all
        .iter()
        .filter_map(|node| wave(node).map(|(own, inside)| (node, own, inside)))
        .collect();
    // One angle that is twice another.
    for (call, function, large) in &own {
        for (_, _, small) in &own {
            let twice = Node::product(vec![Node::whole(2), anew(small)]);
            if simple(&twice, style)?.key() != simple(large, style)?.key() {
                continue;
            }
            let (sin, cos) = (of("sin", small), of("cos", small));
            let two = |node: Node| Node::product(vec![Node::whole(2), node]);
            let to = if *function == "sin" {
                Node::product(vec![Node::whole(2), sin, cos])
            } else if there(&sin) {
                Node::sum(vec![Node::whole(1), two(square(sin)).minus()])
            } else {
                Node::sum(vec![two(square(cos)), Node::whole(1).minus()])
            };
            story.add(
                put(&now, &call.key(), &to),
                Vec::new(),
                tr!("solve.waves.write_the_double_angle_out"),
                tr!("solve.waves.double_angles"),
            );
            story.simplify()?;
            return Ok(Round::Done);
        }
    }
    let Some((_, _, inside)) = own.first() else {
        return Ok(Round::None);
    };
    let (sin, cos) = (of("sin", inside), of("cos", inside));
    if own.len() != 2 || all.len() != 2 || !there(&sin) || !there(&cos) {
        return Ok(Round::None);
    }
    // A square of one of them says what the square of the other one is.
    fn squares(node: &Node, key: &str, to: &Node) -> Node {
        match &node.kind {
            Pow(base, times) if base.key() == key && times.plain() == Some(Q::whole(2)) => {
                anew(to)
            }
            _ => node.with(&mut |part| squares(part, key, to)),
        }
    }
    for (from, other) in [(&sin, &cos), (&cos, &sin)] {
        let key = from.key();
        let to = Node::sum(vec![Node::whole(1), square(anew(other)).minus()]);
        let next = squares(&now, &key, &to);
        if next.any(&|node| node.key() == key) {
            continue;
        }
        story.add(
            next,
            Vec::new(),
            tr!("solve.waves.leave_one_function"),
            tr!("solve.waves.sine_and_cosine_make_1"),
        );
        story.simplify()?;
        return Ok(Round::Done);
    }
    // Nothing but so many sines and so many cosines: one divided by the other is a tangent.
    let (mut sines, mut cosines) = (Vec::new(), Vec::new());
    for term in terms {
        if let Some(rest) = beside(term, &sin, name) {
            sines.push(rest);
        } else if let Some(rest) = beside(term, &cos, name) {
            cosines.push(rest);
        } else {
            return Ok(Round::None);
        }
    }
    let sines = simple(&Node::sum(sines), style)?;
    let cosines = simple(&Node::sum(cosines), style)?;
    if sines.is_zero() || cosines.is_zero() {
        return Ok(Round::None);
    }
    let far = simple(&Node::over(cosines.minus(), sines), style)?;
    let what = tr!("solve.equation.divide_both_sides_by_factor", factor = story.tex(&cos));
    story.add(
        is_equal(of("tan", inside), far),
        Vec::new(),
        what,
        tr!("solve.waves.sine_over_cosine"),
    );
    Ok(Round::Done)
}
