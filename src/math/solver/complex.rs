//! Numbers with an imaginary part: written as `a+bi`, or by their size and angle.

use super::branch::put;
use super::node::Kind::*;
use super::node::{Id, Node, Q, Sign};
use super::simplify::{Stuck, anew, simple};
use super::term::Term;
use super::{Change, End, Story, Style, UNKNOWN};
use crate::interface::i18n::label;

fn unknown() -> Stuck {
    label(UNKNOWN).into()
}

fn i() -> Node {
    Node::var("i")
}

fn square(node: &Node) -> Node {
    Node::power(anew(node), Node::whole(2))
}

pub(super) fn has(node: &Node) -> bool {
    node.has("i")
}

/// Whether a term is a number with `i` in it and no other letter.
pub(super) fn is_number(node: &Node) -> bool {
    let large = |node: &Node| {
        matches!(node.kind, Slope(..) | Area(..) | Sum(..) | Limit(..) | Rel(..) | List(..))
    };
    node.letters() == ["i"] && !node.any(&large)
}

/// The real part and what `i` is multiplied with, of a sum of the two.
pub(super) fn standard(node: &Node, style: Style) -> Option<[Node; 2]> {
    if let Div(top, low) = &node.kind
        && !has(low)
        && matches!(top.kind, Add(_))
    {
        let over = |part: Node| simple(&Node::over(part, anew(low)), style).ok();
        let [real, other] = standard(top, style)?;
        return Some([over(real)?, over(other)?]);
    }
    if let Neg(a) = &node.kind {
        let turned = |part: Node| simple(&part.minus(), style).ok();
        let [real, other] = standard(a, style)?;
        return Some([turned(real)?, turned(other)?]);
    }
    let (mut real, mut other) = (Vec::new(), Vec::new());
    for one in node.terms() {
        if !has(&one) {
            real.push(anew(&one));
            continue;
        }
        if !matches!(node.kind, Add(_)) || !matches!(one.kind, Div(..) | Neg(_)) {
            let mut term = Term::of(&one)?;
            let at = term.bases.iter().position(|(base, times)| *times == 1 && super::alone(base, "i"))?;
            term.bases.remove(at);
            let rest = term.node();
            if has(&rest) {
                return None;
            }
            other.push(anew(&rest));
            continue;
        }
        let [a, b] = standard(&one, style)?;
        real.push(a);
        other.push(b);
    }
    let whole = |all: Vec<Node>| simple(&Node::sum(all), style).ok();
    Some([whole(real)?, whole(other)?])
}

/// `a+bi`, without a part that is nothing.
pub(super) fn joined(real: &Node, other: &Node) -> Node {
    let mut all = Vec::new();
    if !real.is_zero() {
        all.push(anew(real));
    }
    if !other.is_zero() {
        let own = Term { count: Q::ONE, decimal: false, bases: vec![(i(), 1)] };
        let term = Term::of(other).and_then(|other| other.times(&own));
        all.push(term.map_or_else(|| Node::product(vec![anew(other), i()]), |term| anew(&term.node())));
    }
    Node::sum(all)
}

struct Turn {
    from: Id,
    to: Node,
    what: String,
    why: String,
}

/// The first thing that has to do with `i` that can be worked out, from the inside out.
fn next(node: &Node, style: Style) -> Result<Option<Turn>, Stuck> {
    for part in node.parts() {
        if let Some(found) = next(part, style)? {
            return Ok(Some(found));
        }
    }
    let tex = |node: &Node| super::write::tex(node, style);
    let turn = |to: Node, what: String, why: &str| {
        Ok(Some(Turn { from: node.id, to, what, why: why.into() }))
    };
    match &node.kind {
        Call("conj", a) => {
            let to = match standard(a, style) {
                Some([real, other]) => joined(&real, &simple(&other.minus(), style)?),
                None => put(a, &i().key(), &i().minus()),
            };
            turn(to, tr!("solve.complex.turn_the_sign").into(), tr!("solve.complex.the_conjugate"))
        }
        Call("abs", a) if has(a) => {
            let Some([real, other]) = standard(a, style) else { return Ok(None) };
            let all = [&real, &other].into_iter().filter(|part| !part.is_zero()).map(square);
            let to = Node::new(Root(Box::new(Node::sum(all.collect())), 2));
            turn(to, tr!("solve.complex.the_size_of", term = tex(a)), tr!("solve.complex.by_pythagoras"))
        }
        Root(a, 2) if a.plain().is_some_and(|q| q.top < 0) => {
            let size = simple(&(**a).clone().minus(), style)?;
            let to = Node::product(vec![Node::new(Root(Box::new(size), 2)), i()]);
            turn(to, tr!("solve.complex.take_the_minus_out").into(), tr!("solve.complex.i_is_the_root"))
        }
        Pow(base, up) if matches!(base.kind, Fixed("e", _)) && has(up) => {
            let Some([real, angle]) = standard(up, style) else { return Ok(None) };
            let wave = |name: &'static str| Node::new(Call(name, Box::new(anew(&angle))));
            let circle = Node::sum(vec![wave("cos"), Node::product(vec![i(), wave("sin")])]);
            let to = match real.is_zero() {
                true => circle,
                false => Node::product(vec![Node::power(anew(base), real), circle]),
            };
            turn(to, tr!("solve.complex.use_eulers_formula").into(), tr!("solve.complex.eulers_formula"))
        }
        Pow(base, up) if has(base) => {
            let Some(times) = up.plain().filter(|q| q.is_whole()).map(|q| q.top) else {
                return Ok(None);
            };
            if super::alone(base, "i") {
                let to = match times.rem_euclid(4) {
                    0 => Node::whole(1),
                    1 => i(),
                    2 => Node::whole(1).minus(),
                    _ => i().minus(),
                };
                let what = tr!("solve.complex.a_power_of_i", power = tex(node), value = tex(&to));
                return turn(to, what, tr!("solve.complex.four_steps_around"));
            }
            if times < 0 {
                let low = Node::power((**base).clone(), Node::whole(-times));
                let what = tr!("solve.simplify.write_it_as_a_fraction");
                return turn(Node::over(Node::whole(1), low), what.into(), tr!("solve.simplify.every_time_the_power_drops_by_one"));
            }
            if times < 3 || times > 64 || standard(base, style).is_none() {
                return Ok(None);
            }
            // Squares of squares take far fewer steps than all brackets one after the other.
            let twice = worked(&square(base), style)?;
            let half = Node::whole(times / 2);
            let mut all = vec![if times / 2 == 1 { anew(&twice) } else { Node::power(anew(&twice), half) }];
            if times % 2 == 1 {
                all.push(anew(base));
            }
            let what = tr!("solve.complex.square_first", term = tex(&square(base)), value = tex(&twice));
            turn(Node::product(all), what, tr!("solve.complex.powers_in_pairs"))
        }
        Div(top, low) | Ratio(top, low) if has(low) => {
            let Some([real, other]) = standard(low, style) else { return Ok(None) };
            let turned = joined(&real, &simple(&anew(&other).minus(), style)?);
            let all = [&real, &other].into_iter().filter(|part| !part.is_zero()).map(square);
            let what = tr!("solve.complex.multiply_both_by", term = tex(&turned));
            let to = Node::over(Node::product(vec![(**top).clone(), turned]), Node::sum(all.collect()));
            turn(to, what, tr!("solve.complex.then_no_i_is_below"))
        }
        _ => Ok(None),
    }
}

/// What a number comes to, as `a+bi`.
pub(super) fn worked(node: &Node, style: Style) -> Result<Node, Stuck> {
    let mut own = Story::new(node, style);
    work(&mut own)?;
    Ok(own.now)
}

/// Works a number out until it is `a+bi`.
pub(super) fn work(story: &mut Story) -> Result<[Node; 2], Stuck> {
    let style = story.style;
    for _ in 0..60 {
        if let Some(turn) = next(&story.now, style)? {
            let after = story.now.swapped(turn.from, &turn.to, true);
            story.add(after, Vec::new(), turn.what, turn.why);
            continue;
        }
        let before = story.now.key();
        story.simplify()?;
        if story.now.key() == before {
            let parts = standard(&story.now, style).ok_or_else(unknown)?;
            let after = joined(&parts[0], &parts[1]);
            story.add(
                after,
                Vec::new(),
                tr!("solve.complex.real_part_first"),
                tr!("solve.complex.the_two_parts"),
            );
            return Ok(parts);
        }
    }
    Err(unknown())
}

pub(super) fn number(story: &mut Story) -> Result<End, Stuck> {
    work(story)?;
    Ok(End::Done(None))
}

/// The size of `a+bi` and its angle, from half a turn below to half a turn above zero.
pub(super) fn sized([real, other]: &[Node; 2], style: Style) -> Result<[Node; 2], Stuck> {
    let all = [real, other].into_iter().filter(|part| !part.is_zero()).map(square);
    let size = simple(&Node::new(Root(Box::new(Node::sum(all.collect())), 2)), style)?;
    Ok([size, simple(&angle([real, other])?, style)?])
}

fn angle([real, other]: [&Node; 2]) -> Result<Node, Stuck> {
    let sign = |node: &Node| node.value(&|_| None).ok_or_else(unknown);
    let (x, y) = (sign(real)?, sign(other)?);
    let pi = || Node::new(Fixed(r"\pi", std::f64::consts::PI));
    if x == 0.0 {
        let half = Node::over(pi(), Node::whole(2));
        return if y == 0.0 { Err(unknown()) } else { Ok(if y < 0.0 { half.minus() } else { half }) };
    }
    if y == 0.0 {
        return Ok(if x < 0.0 { pi() } else { Node::whole(0) });
    }
    let share = Node::over(anew(other), anew(real));
    let own = Node::new(Call("arctan", Box::new(share)));
    Ok(match (x < 0.0, y < 0.0) {
        (false, _) => own,
        (true, false) => Node::sum(vec![own, pi()]),
        (true, true) => Node::sum(vec![own, pi().minus()]),
    })
}

/// Pushes the steps of a small line of its own, such as `r = …`.
fn aside(story: &mut Story, name: &str, value: Node, what: &str, why: &str) -> Result<Node, Stuck> {
    let mut own = Story::new(&value, story.style);
    own.simplify()?;
    let line = |value: &Node| Node::rel(Sign::Equal, Node::var(name), value.clone());
    story.add(line(&value), Vec::new(), what, why);
    for change in own.all {
        story.push(Change { after: line(&change.after), ..change });
    }
    Ok(own.now)
}

pub(super) fn polar(story: &mut Story) -> Result<End, Stuck> {
    let style = story.style;
    // What is written with an angle already only needs another look.
    let parts = work(story)?;
    let given = story.now.clone();
    if parts.iter().all(Node::is_zero) {
        return Err(unknown());
    }
    let all = parts.iter().filter(|part| !part.is_zero()).map(square);
    let size = Node::new(Root(Box::new(Node::sum(all.collect())), 2));
    let what = tr!("solve.complex.the_size_of", term = story.tex(&given));
    let size = aside(story, "r", size, &what, tr!("solve.complex.by_pythagoras"))?;
    let turn = aside(
        story,
        r"\varphi",
        angle([&parts[0], &parts[1]])?,
        tr!("solve.complex.find_the_angle"),
        tr!("solve.complex.the_angle_from_the_right"),
    )?;
    let sized = |node: Node| match size.plain() {
        Some(Q::ONE) => node,
        // Several factors stay factors of one product.
        _ => match anew(&size).kind {
            Mul(all) => Node::product(all.into_iter().chain([node]).collect()),
            _ => Node::product(vec![anew(&size), node]),
        },
    };
    let wave = |name: &'static str| Node::new(Call(name, Box::new(anew(&turn))));
    let circle = Node::sum(vec![wave("cos"), Node::product(vec![i(), wave("sin")])]);
    story.add(
        sized(circle),
        Vec::new(),
        tr!("solve.complex.put_size_and_angle_together"),
        tr!("solve.complex.right_and_up"),
    );
    if style == Style::European {
        story.add(
            sized(around(&turn)),
            Vec::new(),
            tr!("solve.complex.use_eulers_formula"),
            tr!("solve.complex.eulers_formula"),
        );
    }
    Ok(End::Done(None))
}

/// `e` to the power of `i` times an angle.
pub(super) fn around(angle: &Node) -> Node {
    let e = Node::new(Fixed("e", std::f64::consts::E));
    Node::power(e, joined(&Node::whole(0), angle))
}
