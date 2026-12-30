//! Integrals of powers of sines and cosines, and those in which a letter is written as one of them to
//! get rid of a root.

use super::area::{of, power, times, whole};
use super::branch::{fresh, put};
use super::node::Kind::*;
use super::node::{Node, Q};
use super::simplify::{Stuck, anew, simple};
use super::term::{Term, line, powers, sum};
use super::{Change, Story, UNKNOWN};
use crate::interface::i18n::label;

fn call(name: &'static str, inside: &Node) -> Node {
    Node::new(Call(name, Box::new(anew(inside))))
}

fn square(node: Node) -> Node {
    Node::power(node, Node::whole(2))
}

/// Powers of sines and cosines written so that they can be integrated, and which words go with it.
pub(super) fn rewritten(moving: &[(Node, i64)], name: &str, story: &Story) -> Option<(Node, String, String)> {
    let mut all: Vec<(&'static str, &Node, i64)> = Vec::new();
    for (base, times) in moving {
        let Call(own @ ("sin" | "cos"), angle) = &base.kind else {
            return None;
        };
        line(angle, name)?;
        all.push((*own, &**angle, *times));
    }
    // Two different angles are written as their sum and their difference.
    if let [(first, a, 1), (second, b, 1)] = all[..]
        && a.key() != b.key()
    {
        let (first, a, second, b) =
            if first == "cos" { (second, b, first, a) } else { (first, a, second, b) };
        let angles = [
            Node::sum(vec![anew(a), anew(b).minus()]),
            Node::sum(vec![anew(a), anew(b)]),
        ];
        let [less, more] = angles.map(|angle| simple(&angle, story.style).ok());
        let (less, more) = (less?, more?);
        let (own, minus) = match (first, second) {
            ("sin", "sin") => ("cos", true),
            ("sin", _) => ("sin", false),
            _ => ("cos", false),
        };
        let last = Node::over(call(own, &more), Node::whole(2));
        let last = if minus { last.minus() } else { last };
        let to = Node::sum(vec![Node::over(call(own, &less), Node::whole(2)), last]);
        let why = tr!("solve.area.two_waves_make_a_sum");
        return Some((to, tr!("solve.area.write_the_product_as_a_sum").into(), why.into()));
    }
    let angle = all.first()?.1;
    if all.iter().any(|(_, own, _)| own.key() != angle.key()) {
        return None;
    }
    let times = |name: &str| all.iter().filter(|(own, ..)| *own == name).map(|(.., times)| times).sum();
    let (sin, cos): (i64, i64) = (times("sin"), times("cos"));
    let raised = |node: Node, times: i64| match times {
        1 => node,
        _ => Node::power(node, Node::whole(times.into())),
    };
    let odd = |times: i64| times > 1 && times % 2 == 1;
    if odd(sin) || odd(cos) {
        // One of them stays as the slope of the other, and the rest is written with that one.
        let (own, left, other, more) =
            if odd(sin) { ("sin", sin, "cos", cos) } else { ("cos", cos, "sin", sin) };
        let rest = Node::sum(vec![Node::whole(1), square(call(other, angle)).minus()]);
        let mut factors = vec![raised(rest, (left - 1) / 2)];
        if more != 0 {
            factors.push(raised(call(other, angle), more));
        }
        factors.push(call(own, angle));
        let what = tr!("solve.area.keep_one_of_them", term = story.tex(&call(own, angle)));
        let why = tr!("solve.waves.sine_and_cosine_make_1");
        return Some((Node::product(factors), what, why.into()));
    }
    if sin < 0 || cos < 0 || sin + cos > 8 {
        return None;
    }
    let twice = simple(&Node::product(vec![Node::whole(2), anew(angle)]), story.style).ok()?;
    let half = |minus: bool| {
        let wave = call("cos", &twice);
        let wave = if minus { wave.minus() } else { wave };
        Node::over(Node::sum(vec![Node::whole(1), wave]), Node::whole(2))
    };
    let factors = [(sin, true), (cos, false)].into_iter().filter(|(times, _)| *times > 0);
    let factors = factors.map(|(times, minus)| raised(half(minus), times / 2));
    let to = simple(&Node::product(factors.collect()), story.style).ok()?;
    let terms = match &to.kind {
        // Every term gets a fraction of its own.
        Div(top, low) => top.terms().iter().map(|term| match &term.kind {
            Neg(a) => Node::over((**a).clone(), anew(low)).minus(),
            _ => Node::over(term.clone(), anew(low)),
        }).collect(),
        _ => to.terms(),
    };
    let why = tr!("solve.area.half_the_angle");
    Some((Node::sum(terms), tr!("solve.area.halve_the_powers").into(), why.into()))
}

/// What a letter is written as, for something with `c+ax²` in it.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// `√(c-x²)` with a sine.
    Sine,
    /// Whole powers of `x²+c` with a tangent.
    Tangent,
    /// `√(x²+c)` with a hyperbolic sine.
    Rising,
    /// `√(x²-c)` with a hyperbolic cosine.
    Falling,
}

/// Writes the letter as a function of another one that makes a square of what is under a root,
/// integrates that, and goes back.
pub(super) fn changed(
    story: &mut Story,
    area: &Node,
    moving: &[(Node, i64)],
    front: &Term,
    name: &str,
) -> Result<bool, Stuck> {
    let Some((way, sizes, body, rest)) = shape(moving, name) else {
        return Ok(false);
    };
    let unknown = || Stuck::from(label(UNKNOWN));
    let letter = fresh(&story.now);
    let t = Node::var(&*letter);
    let own = put(&body, &Node::var("t").key(), &t);
    let mut inner = Story::new(&of(own, &letter), story.style);
    inner.deep = story.deep;
    let started = story.now.clone();
    let place = |node: &Node, by: &Term| -> Result<Node, Stuck> {
        let to = by.times(front).and_then(|by| times(node, &by)).ok_or_else(unknown)?;
        Ok(started.swapped(area.id, &to, true))
    };
    let named = |own: &'static str| Node::new(Call(own, Box::new(t.clone())));
    let wave = match way {
        Way::Sine => named("sin"),
        Way::Tangent => named("tan"),
        Way::Rising => named("sinh"),
        Way::Falling => named("cosh"),
    };
    let [size, under] = sizes;
    let letter_is = simple(&Node::product(vec![anew(&size), wave]), story.style)?;
    let first = place(&inner.now, &rest)?;
    let what = tr!("solve.area.write_the_letter_as", letter = name, term = story.tex(&letter_is));
    let why = match way {
        Way::Sine => tr!("solve.waves.sine_and_cosine_make_1"),
        Way::Tangent => tr!("solve.area.tangent_and_cosine"),
        _ => tr!("solve.area.the_hyperbolic_ones"),
    };
    whole(&mut inner, &letter)?;
    story.add(first, Vec::new(), what, why);
    for change in inner.all {
        let after = place(&change.after, &rest)?;
        story.push(Change { after, groups: Vec::new(), ..change });
    }
    // The letter itself again, and what the functions of the other one are.
    let x = || Node::var(name);
    let root = || Node::new(Root(Box::new(anew(&under)), 2));
    let part = || Node::over(x(), anew(&size));
    // The size of the number under the root, written as a root.
    let low = powers(&under, name).ok_or_else(unknown)?;
    let far = |q: Q| match q.root(2) {
        Some(root) => Node::number(root, false),
        None => Node::new(Root(Box::new(Node::number(q, false)), 2)),
    };
    let c = far(Q { top: low[0].top.abs(), low: low[0].low });
    let a = far(Q { top: low[2].top.abs(), low: low[2].low });
    let sized = || {
        let all = vec![Node::product(vec![anew(&a), x()]), root()];
        call("ln", &call("abs", &Node::sum(all)))
    };
    let (functions, own) = match way {
        Way::Sine => (
            vec![("sin", part()), ("cos", Node::over(root(), anew(&c))),
                ("tan", Node::over(Node::product(vec![anew(&a), x()]), root()))],
            call("arcsin", &part()),
        ),
        Way::Tangent => (
            vec![("sin", Node::over(Node::product(vec![anew(&a), x()]), root())),
                ("cos", Node::over(anew(&c), root())), ("tan", part())],
            call("arctan", &part()),
        ),
        Way::Rising => (
            vec![("sinh", part()), ("cosh", Node::over(root(), anew(&c))),
                ("tanh", Node::over(Node::product(vec![anew(&a), x()]), root()))],
            sized(),
        ),
        Way::Falling => (
            vec![("cosh", part()), ("sinh", Node::over(root(), anew(&c))),
                ("tanh", Node::over(root(), Node::product(vec![anew(&a), x()])))],
            sized(),
        ),
    };
    let mut back = single(&inner.now, &letter);
    for (function, to) in functions {
        back = put(&back, &named(function).key(), &to);
    }
    let back = simple(&put(&back, &t.key(), &own), story.style)?;
    if back.has(&letter) {
        return Err(unknown());
    }
    let after = place(&back, &rest)?;
    let what = tr!("solve.area.go_back_to", letter = name);
    story.add(after, Vec::new(), what, tr!("solve.area.the_letter_was_only_a_help"));
    Ok(true)
}

/// Sines and cosines of twice an angle, written with the angle itself.
fn single(node: &Node, letter: &str) -> Node {
    if let Call(own @ ("sin" | "cos"), angle) = &node.kind
        && let Some((rate, rest)) = line(angle, letter)
        && rest.is_empty()
        && rate.bases.is_empty()
        && rate.count.is_whole()
        && rate.count.top > 0
        && rate.count.top % 2 == 0
    {
        let half = Term { bases: vec![(Node::var(letter), 1)], ..rate.with(Q::whole(rate.count.top / 2)) };
        let half = half.node();
        let wave = |name: &'static str| single(&call(name, &half), letter);
        return if *own == "sin" {
            Node::product(vec![Node::whole(2), wave("sin"), wave("cos")])
        } else {
            let less = Node::product(vec![Node::whole(2), square(wave("sin"))]);
            Node::sum(vec![Node::whole(1), less.minus()])
        };
    }
    node.with(&mut |part| single(part, letter))
}

/// A sum such as `x⁴+2x²+1` as a power of `x²+1`, and which one.
fn repeated(node: &Node, name: &str) -> Option<(Node, i64)> {
    let all = powers(node, name)?;
    let times = (all.len() - 1) / 2;
    if times < 2 || all.len() % 2 == 0 {
        return None;
    }
    let a = all.last()?.root(times as u32)?;
    let more = a.power(times as i64 - 1)?.times(Q::whole(times as i128))?;
    let base = sum(&[all[2 * times - 2].over(more)?, Q::ZERO, a], name, false);
    let whole = Node::power(base.clone(), Node::whole(times as i128));
    (powers(&whole, name)? == all).then_some((base, times as i64))
}

/// How a letter can be written: its size and what is under the root, what there is to integrate by
/// `t` then, and what stands in front of it.
#[allow(clippy::type_complexity)]
fn shape(moving: &[(Node, i64)], name: &str) -> Option<(Way, [Node; 2], Node, Term)> {
    let mut up = 0;
    // How often the root is there. Without one it is there twice.
    let mut found: Option<(Node, i64)> = None;
    for (base, times) in moving {
        if super::alone(base, name) {
            up = *times;
            continue;
        }
        let (inside, own) = power(base, *times)?;
        let own = own.times(Q::whole(2)).filter(|own| own.is_whole())?;
        let (inside, more) = repeated(inside, name).unwrap_or_else(|| (inside.clone(), 1));
        let own = i64::try_from(own.top).ok()? * more;
        let before = match &found {
            Some((other, _)) if other.key() != inside.key() => return None,
            Some((_, before)) => *before,
            None => 0,
        };
        found = Some((inside, before + own));
    }
    let (under, times) = found?;
    let rooted = times % 2 != 0;
    let [c, Q::ZERO, a] = powers(&under, name)?[..] else {
        return None;
    };
    let way = match (c.top > 0, a.top > 0) {
        (true, false) if rooted => Way::Sine,
        (true, true) if rooted => Way::Rising,
        (false, true) if rooted && c != Q::ZERO => Way::Falling,
        (true, true) if times < -2 => Way::Tangent,
        _ => return None,
    };
    let size = |q: Q| Q { top: q.top.abs(), low: q.low };
    let root = |q: Q| match q.root(2) {
        Some(root) => Node::number(root, false),
        None => Node::new(Root(Box::new(Node::number(q, false)), 2)),
    };
    // The letter is `k` times the function, and the root is `r` times the other one.
    let (k, r) = (root(size(c).over(size(a))?), root(size(c)));
    let (own, other, powers) = match way {
        Way::Sine => ("sin", "cos", [up, times + 1]),
        Way::Tangent => ("sin", "cos", [up, -times - 2 - up]),
        Way::Rising => ("sinh", "cosh", [up, times + 1]),
        Way::Falling => ("cosh", "sinh", [up, times + 1]),
    };
    if powers.iter().any(|times| times.abs() > 8) {
        return None;
    }
    let t = Node::var("t");
    let bases = vec![(call(own, &t), powers[0]), (call(other, &t), powers[1])];
    let mut body = Term { count: Q::ONE, decimal: false, bases };
    body.bases.retain(|(_, times)| *times != 0);
    let rest = Term::of(&k)?.power(up + 1)?.times(&Term::of(&r)?.power(times)?)?;
    Some((way, [k, anew(&under)], body.node(), rest))
}
