//! Integrals, one rule at a time, with limits or without.

use super::branch::{fresh, put};
use super::area_waves::{changed, rewritten};
use super::fractions::{apart, sloped, squared};
use super::higher::factored;
use super::improper::{improper, is_improper};
use super::node::Kind::*;
use super::node::{Node, Q};
use super::simplify::{Stuck, anew, simplify};
use super::slope::differentiate;
use super::term::{Term, line, powers, sum};
use super::write::decimal;
use super::{Change, End, Group, Story, Style, UNKNOWN, group};
use crate::interface::i18n::label;

const ONE: Term = Term {
    count: Q::ONE,
    decimal: false,
    bases: Vec::new(),
};

fn unknown() -> Stuck {
    label(UNKNOWN).into()
}

pub(super) fn of(inside: Node, name: &str) -> Node {
    Node::new(Area(Box::new(inside), name.into(), None))
}

pub(super) fn integrate(story: &mut Story, name: &str) -> Result<End, Stuck> {
    let Area(inside, _, ends) = story.now.kind.clone() else {
        return Err(unknown());
    };
    if inside.has("C") {
        return Err(unknown());
    }
    let mut own = Story::new(&of((*inside).clone(), name), story.style);
    whole(&mut own, name)?;
    let Some(ends) = ends else {
        for change in own.all {
            story.push(change);
        }
        let mut terms = story.now.terms();
        let constant = Node::var("C");
        let groups = vec![group([], [constant.id])];
        terms.push(constant);
        story.add(
            Node::sum(terms),
            groups,
            tr!("solve.area.add_a_constant"),
            tr!("solve.area.a_constant_has_no_slope"),
        );
        return Ok(End::Done(None));
    };
    if is_improper(&inside, name, &ends) {
        return improper(story, &inside, name, &ends, own);
    }
    for change in own.all {
        let after = Node::new(Reach(Box::new(change.after), name.into(), ends.clone()));
        story.push(Change { after, ..change });
    }
    let key = Node::var(name).key();
    // Each is a formula of its own, or what is worked out in one of them would show in both.
    let [low, high] = ends.each_ref().map(|end| anew(&put(&own.now, &key, end)));
    story.add(
        Node::sum(vec![high, low.minus()]),
        Vec::new(),
        tr!("solve.area.put_in_the_limits"),
        tr!("solve.area.upper_less_lower"),
    );
    story.simplify()?;
    let value = story.now.value(&|_| None).filter(|_| story.now.plain().is_none());
    let near = value.and_then(|value| Q::new((value * 1000.0).round() as i128, 1000));
    Ok(End::Done(near.map(|near| {
        let answers = format!("${}$", decimal(near, story.style));
        tr!("solve.clear.that_is_about", answers = answers)
    })))
}

/// The integrals that are still to be worked out.
fn areas(node: &Node) -> Vec<Node> {
    match &node.kind {
        Area(..) => vec![node.clone()],
        _ => node.parts().into_iter().flat_map(areas).collect(),
    }
}

pub(super) fn whole(story: &mut Story, name: &str) -> Result<(), Stuck> {
    story.deeper()?;
    story.simplify()?;
    let first = begun(&story.now);
    for _ in 0..30 {
        let all = areas(&story.now);
        if all.is_empty() {
            return story.simplify();
        }
        step(story, &all, name)?;
        if let Some(to) = first.as_ref().and_then(|first| returned(first, &begun(&story.now)?)) {
            story.add(
                to,
                Vec::new(),
                tr!("solve.area.the_same_integral_is_back"),
                tr!("solve.area.put_both_on_one_side"),
            );
        }
    }
    Err(unknown())
}

/// A sum with one integral in it: how often it is there, what is inside, and the other terms.
fn begun(node: &Node) -> Option<(Q, String, Vec<Node>)> {
    let (mut own, mut rest) = (None, Vec::new());
    for term in node.terms() {
        if areas(&term).is_empty() {
            rest.push(term);
            continue;
        }
        let term = Term::of(&term)?;
        let [(area, 1)] = &term.bases[..] else { return None };
        let Area(inside, ..) = &area.kind else { return None };
        let inside = Term::of(inside)?;
        if own.replace((term.count.times(inside.count)?, inside.unit())).is_some() {
            return None;
        }
    }
    let (count, unit) = own?;
    Some((count, unit, rest))
}

/// What a sum is if the integral it began with is in it again, but not as often.
fn returned(first: &(Q, String, Vec<Node>), now: &(Q, String, Vec<Node>)) -> Option<Node> {
    if first.1 != now.1 || first.0 == now.0 {
        return None;
    }
    let less = first.0.plus(now.0.minus())?;
    let with = |rest: &[Node], count: Q| {
        let by = Term { count, ..ONE };
        times(&Node::sum(rest.to_vec()), &by)
    };
    let all = [with(&now.2, first.0.over(less)?)?, with(&first.2, now.0.minus().over(less)?)?];
    let terms = all.iter().flat_map(Node::terms).filter(|term| !term.is_zero());
    Some(Node::sum(terms.collect()))
}

/// What is left of an integral in a story of its own.
fn within(inside: Node, name: &str, deep: u8, style: Style) -> Option<Node> {
    let mut own = Story::new(&of(inside, name), style);
    own.deep = deep;
    whole(&mut own, name).ok()?;
    Some(own.now)
}

/// Every term of a sum multiplied by something.
pub(super) fn times(node: &Node, by: &Term) -> Option<Node> {
    let all = node.terms();
    let all = all.iter().map(|term| Some(Term::of(term)?.times(by)?.node()));
    Some(Node::sum(all.collect::<Option<_>>()?))
}

/// Something to a power that may be a fraction: whole powers in front, the rest under a root.
fn raised(base: &Node, q: Q) -> Option<Term> {
    let index = u32::try_from(q.low).ok().filter(|low| *low <= 9)?;
    let count = i64::try_from(q.top.div_euclid(q.low)).ok()?;
    let rest = q.top.rem_euclid(q.low);
    let mut term = ONE;
    if count != 0 {
        term.bases.push((anew(base), count));
    }
    if rest != 0 {
        let inside = match rest {
            1 => anew(base),
            _ => Node::power(anew(base), Node::whole(rest)),
        };
        term.bases.push((Node::new(Root(Box::new(inside), index)), 1));
    }
    Some(term)
}

/// The base of a power or a root, and its exponent.
pub(super) fn power(base: &Node, times: i64) -> Option<(&Node, Q)> {
    let times = Q::whole(times.into());
    match &base.kind {
        Root(inside, index) => Some((&**inside, times.over(Q::whole((*index).into()))?)),
        Pow(inside, own) => Some((&**inside, own.plain()?.times(times)?)),
        _ => Some((base, times)),
    }
}

/// `u^q` with `u` growing by `rate`.
fn grown(base: &Node, q: Q, rate: &Term) -> Option<Node> {
    let next = q.plus(Q::ONE)?;
    if next == Q::ZERO {
        let size = Node::new(Call("abs", Box::new(anew(base))));
        return times(&Node::new(Call("ln", Box::new(size))), &rate.power(-1)?);
    }
    let count = Term {
        count: next,
        ..ONE
    };
    let by = count.times(rate)?.power(-1)?;
    Some(raised(base, next)?.times(&by)?.node())
}

/// The integral of what everybody has to know.
fn known(moving: &[(Node, i64)], name: &str) -> Option<Node> {
    // The letter to any power, however that is written.
    let own = moving.iter().map(|(base, times)| {
        power(base, *times).filter(|(base, _)| super::alone(base, name))
    });
    if let Some(all) = own.collect::<Option<Vec<_>>>() {
        let mut all = all.into_iter();
        let q = all.try_fold(Q::ZERO, |all, (_, q)| all.plus(q))?;
        return grown(&Node::var(name), q, &ONE);
    }
    let [(base, count)] = moving else { return None };
    let call = |name: &'static str, inside: &Node| Node::new(Call(name, Box::new(anew(inside))));
    let half = |node: &Node| Node::over(anew(node), Node::whole(2));
    match &base.kind {
        Pow(own, up) if !own.has(name) => {
            let (rate, _) = line(up, name)?;
            let mut by = rate.times(&Term {
                count: Q::whole((*count).into()),
                ..ONE
            })?;
            if !matches!(own.kind, Fixed("e", _)) {
                by.bases.push((call("ln", own), 1));
            }
            let mut to = by.power(-1)?;
            to.bases.push((anew(base), *count));
            Some(to.node())
        }
        Call(function, u) => {
            let (rate, _) = line(u, name)?;
            let to = match (*function, *count) {
                ("sin", 1) => call("cos", u).minus(),
                ("cos", 1) => call("sin", u),
                ("tan", 1) => call("ln", &call("abs", &call("cos", u))).minus(),
                ("cot", 1) => call("ln", &call("abs", &call("sin", u))),
                ("sinh", 1) => call("cosh", u),
                ("cosh", 1) => call("sinh", u),
                ("tanh", 1) => call("ln", &call("cosh", u)),
                ("tan", 2) => Node::sum(vec![call("tan", u), anew(u).minus()]),
                ("cos", -1) | ("sec", 1) => {
                    let top = Node::sum(vec![Node::whole(1), call("sin", u)]);
                    call("ln", &call("abs", &Node::over(top, call("cos", u))))
                }
                ("sin", -1) | ("csc", 1) => call("ln", &call("abs", &call("tan", &half(u)))),
                ("sec", 2) => call("tan", u),
                ("csc", 2) => call("cot", u).minus(),
                ("sinh", 2) | ("cosh", 2) => {
                    let wave = half(&Node::product(vec![call("sinh", u), call("cosh", u)]));
                    let own = half(u);
                    Node::sum(vec![wave, if *function == "sinh" { own.minus() } else { own }])
                }
                ("cosh", -2) => call("tanh", u),
                ("sinh", -2) => Node::over(call("cosh", u), call("sinh", u)).minus(),
                ("cos", -2) => call("tan", u),
                ("sin", -2) => call("cot", u).minus(),
                ("sin", 2) | ("cos", 2) => {
                    let wave = half(&Node::product(vec![call("sin", u), call("cos", u)]));
                    let wave = if *function == "sin" { wave.minus() } else { wave };
                    Node::sum(vec![half(u), wave])
                }
                ("ln", 1) => {
                    let first = Node::product(vec![anew(u), call("ln", u)]);
                    Node::sum(vec![first, anew(u).minus()])
                }
                _ => return None,
            };
            times(&to, &rate.power(-1)?)
        }
        _ => {
            let (inside, q) = power(base, *count)?;
            if let Some((rate, _)) = line(inside, name) {
                return grown(inside, q, &rate);
            }
            // `1/(x²+c)`, and one over the root of `c-x²`.
            let all = powers(inside, name)?;
            let plain = match all[..] {
                [c, Q::ZERO, a] if c.top > 0 => (a == Q::ONE) == (q == Q::ONE.minus()),
                _ => false,
            };
            if !plain {
                return round(inside, q, name);
            }
            let [c, _, a] = all[..] else { return None };
            let root = match c.root(2) {
                Some(root) => Node::number(root, false),
                None => Node::new(Root(Box::new(Node::number(c, false)), 2)),
            };
            let part = match root.plain() {
                Some(Q::ONE) => Node::var(name),
                _ => Node::over(Node::var(name), anew(&root)),
            };
            if a == Q::ONE && q == Q::ONE.minus() {
                let to = call("arctan", &part);
                return times(&to, &Term::of(&root)?.power(-1)?);
            }
            (a == Q::ONE.minus() && q == Q { top: -1, low: 2 }).then(|| call("arcsin", &part))
        }
    }
}

/// One over `u²+c`, or over the root of `u²+c` or `c-u²`, with `u` having the letter once.
fn round(inside: &Node, q: Q, name: &str) -> Option<Node> {
    let terms = inside.terms();
    let (own, rest): (Vec<_>, Vec<_>) = terms.iter().partition(|term| term.has(name));
    let ([own], [rest]) = (&own[..], &rest[..]) else { return None };
    let c = rest.plain()?;
    let (square, minus) = match &own.kind {
        Neg(a) => (&**a, true),
        _ => (*own, false),
    };
    let Pow(u, up) = &square.kind else { return None };
    let (rate, _) = line(u, name).filter(|_| up.plain() == Some(Q::whole(2)))?;
    let call = |name: &'static str, inside: Node| Node::new(Call(name, Box::new(inside)));
    let root = match c.root(2) {
        Some(root) => Node::number(root, false),
        None => Node::new(Root(Box::new(Node::number(c, false)), 2)),
    };
    let part = Node::over(anew(u), anew(&root));
    let half = Q { top: -1, low: 2 };
    let to = if q == Q::ONE.minus() && !minus && c.top > 0 {
        times(&call("arctan", part), &Term::of(&root)?.power(-1)?)?
    } else if q == half && minus && c.top > 0 {
        call("arcsin", part)
    } else if q == half && !minus {
        let under = Node::new(Root(Box::new(anew(inside)), 2));
        call("ln", call("abs", Node::sum(vec![anew(u), under])))
    } else {
        return None;
    };
    times(&to, &rate.power(-1)?)
}

/// An integral with one letter for something longer whose slope is there as a factor. Gives the
/// result, what the letter stood for, and that slope.
fn substituted(body: &Term, name: &str, story: &Story) -> Option<(Node, Node, Node)> {
    let mut units: Vec<Node> = Vec::new();
    for (base, _) in &body.bases {
        match &base.kind {
            Call(_, inside) => units.extend([base.clone(), (**inside).clone()]),
            Pow(own, up) if !own.has(name) => units.extend([(**up).clone(), base.clone()]),
            Pow(inside, _) | Root(inside, _) => units.push((**inside).clone()),
            _ => units.push(base.clone()),
        }
    }
    // A sine may also stand inside a sum.
    let mut deeper: Vec<&Node> = body.bases.iter().map(|(base, _)| base).collect();
    while let Some(node) = deeper.pop() {
        if let Pow(inside, _) = &node.kind
            && line(inside, name).is_some()
        {
            units.push((**inside).clone());
        }
        if matches!(node.kind, Call(..)) && !units.iter().any(|unit| unit.key() == node.key()) {
            units.push(node.clone());
        }
        deeper.extend(node.parts());
    }
    units.retain(|unit| unit.has(name) && !super::alone(unit, name));
    let letter = fresh(&body.node());
    for unit in units {
        let slope = Node::new(Slope(Box::new(anew(&unit)), name.into(), false));
        let mut own = Story::new(&slope, story.style);
        if differentiate(&mut own, name).is_err() || own.now.is_zero() {
            continue;
        }
        let rest = Term::of(&own.now)
            .and_then(|slope| slope.power(-1))
            .and_then(|by| body.times(&by));
        let Some(rest) = rest else { continue };
        let next = put(&rest.node(), &unit.key(), &Node::var(&*letter));
        if next.has(name) {
            continue;
        }
        if let Some(to) = within(next, &letter, story.deep, story.style) {
            let to = put(&to, &Node::var(&*letter).key(), &unit);
            return Some((to, unit, own.now));
        }
    }
    None
}

/// A power of the letter next to something that stays as simple when it is integrated.
fn parts(moving: &[(Node, i64)], name: &str) -> Option<Node> {
    if let Some(done) = turning(moving, name).or_else(|| undone(moving, name)) {
        return Some(done);
    }
    let [a, b] = moving else { return None };
    let is_power = |one: &(Node, i64)| super::alone(&one.0, name) && one.1 > 0;
    let (own, other) = if is_power(a) { (a, b) } else { (b, a) };
    if !is_power(own) || other.1 != 1 {
        return None;
    }
    let with = |count: Q, times: i64| {
        let mut term = Term { count, ..ONE };
        if times != 0 {
            term.bases.push((Node::var(name), times));
        }
        term
    };
    let count = Q::whole(own.1.into());
    let (first, second) = match &other.0.kind {
        // The logarithm is what gets simpler here, as its slope is one over the letter.
        Call("ln", inside) => {
            let (_, rest) = line(inside, name)?;
            if !rest.is_empty() {
                return None;
            }
            let by = Q::ONE.over(count.plus(Q::ONE)?)?;
            let first = with(by, own.1 + 1).times(&Term::of(&other.0)?)?;
            (first, with(by, own.1))
        }
        Pow(..) | Call("sin" | "cos" | "sinh" | "cosh", _) => {
            let area = Term::of(&known(std::slice::from_ref(other), name)?)?;
            (with(Q::ONE, own.1).times(&area)?, with(count, own.1 - 1).times(&area)?)
        }
        _ => return None,
    };
    Some(Node::sum(vec![first.node(), of(anew(&second.node()), name).minus()]))
}

/// A power of e times a sine or a cosine. Twice of this leads back to where it began.
fn turning(moving: &[(Node, i64)], name: &str) -> Option<Node> {
    let [(a, 1), (b, 1)] = moving else { return None };
    let (up, wave) = if matches!(a.kind, Pow(..)) { (a, b) } else { (b, a) };
    let (Pow(base, _), Call(own @ ("sin" | "cos"), angle)) = (&up.kind, &wave.kind) else {
        return None;
    };
    let (rate, _) = line(angle, name).filter(|_| !base.has(name))?;
    let area = Term::of(&known(&[(up.clone(), 1)], name)?)?;
    let first = Term::of(wave)?.times(&area)?;
    let other = if *own == "sin" { "cos" } else { "sin" };
    let slope = Term::of(&Node::new(Call(other, Box::new(anew(angle)))))?.times(&rate)?;
    let second = of(anew(&slope.times(&area)?.node()), name);
    Some(Node::sum(vec![first.node(), if *own == "sin" { second.minus() } else { second }]))
}

/// Powers of a logarithm, and functions that undo others, alone or next to a power of the letter.
/// They only get simpler when their slope is taken.
fn undone(moving: &[(Node, i64)], name: &str) -> Option<Node> {
    let own = moving.iter().find(|(base, _)| super::alone(base, name)).map_or(0, |(_, own)| *own);
    let mut others = moving.iter().filter(|(base, _)| !super::alone(base, name));
    let (Some((base, count)), None) = (others.next(), others.next()) else { return None };
    let Call(function, inside) = &base.kind else { return None };
    let fits = match *function {
        // Next to the letter one logarithm is done elsewhere.
        "ln" => *count > 1 || *count == 1 && own < 0,
        "arcsin" | "arccos" | "arctan" | "arccot" => *count == 1,
        _ => false,
    };
    if !fits || own == -1 || line(inside, name).is_none() {
        return None;
    }
    let up = Term { count: Q::new(1, i128::from(own) + 1)?, bases: vec![(Node::var(name), own + 1)], ..ONE };
    let up = up.times(&ONE)?;
    let whole = Term { bases: vec![(base.clone(), *count)], ..ONE };
    let slope = Node::new(Slope(Box::new(anew(&whole.node())), name.into(), false));
    let mut slopes = Story::new(&slope, Style::American);
    differentiate(&mut slopes, name).ok()?;
    let second = up.times(&Term::of(&slopes.now)?)?;
    Some(Node::sum(vec![up.times(&whole)?.node(), of(anew(&second.node()), name).minus()]))
}

/// A square below a bar or a root, where the letter is there twice.
fn completed(body: &Term, name: &str) -> Option<Node> {
    let [(base, times)] = &body.bases[..] else { return None };
    let (inside, rooted) = match &base.kind {
        Root(inside, 2) => (&**inside, true),
        _ => (base, false),
    };
    if !(rooted && times.abs() == 1 || !rooted && *times == -1) {
        return None;
    }
    // A root of its own needs no square of a sum of one term.
    if *times == 1 && powers(inside, name)?.get(1) == Some(&Q::ZERO) {
        return None;
    }
    let (front, to) = squared(inside, name).filter(|(_, to)| to.key() != inside.key())?;
    let root = |node: Node| if rooted { Node::new(Root(Box::new(node), 2)) } else { node };
    let front = match front {
        Q::ONE => ONE,
        front => Term::of(&root(Node::number(front, false)))?.power(*times)?,
    };
    let to = root(to);
    Some(front.times(&Term { bases: vec![(to, *times)], ..ONE })?.node())
}

/// One sum of powers divided by another: how often it goes, and what is left.
fn divided(top: &[Q], low: &[Q]) -> Option<(Vec<Q>, Vec<Q>)> {
    let mut rest = top.to_vec();
    let mut all = vec![Q::ZERO; (top.len() + 1).saturating_sub(low.len()).max(1)];
    while rest.len() >= low.len() {
        let at = rest.len() - low.len();
        let by = rest.last()?.over(*low.last()?)?;
        all[at] = by;
        for (i, q) in low.iter().enumerate() {
            rest[at + i] = rest[at + i].plus(q.times(by)?.minus())?;
        }
        rest.pop();
    }
    while rest.last() == Some(&Q::ZERO) {
        rest.pop();
    }
    Some((all, rest))
}

/// A fraction or a product as a sum of simpler ones.
fn split(body: &Term, name: &str) -> Option<Node> {
    let product = |above: bool| -> Option<Vec<Q>> {
        let own = body.bases.iter().filter(|(_, times)| (*times > 0) == above);
        let own = own.map(|(base, times)| match times.abs() {
            1 => base.clone(),
            times => Node::power(base.clone(), Node::whole(times.into())),
        });
        powers(&Node::product(own.collect()), name)
    };
    let fraction = || {
        let (top, low) = (product(true)?, product(false)?);
        if low.len() < 2 {
            return None;
        }
        if top.len() >= low.len() {
            let (all, rest) = divided(&top, &low)?;
            let whole = sum(&all, name, false);
            if rest.is_empty() {
                return Some(whole);
            }
            let rest = Node::over(sum(&rest, name, false), sum(&low, name, false));
            return Some(Node::sum(vec![whole, rest]));
        }
        let (count, factors) = factored(&sum(&low, name, false), name)?;
        let factors = factors.into_iter().map(|(factor, times)| {
            let all = powers(&factor, name)?;
            (times == 1 && all.len() == 2).then_some((factor, all))
        });
        let factors: Vec<(Node, Vec<Q>)> = factors.collect::<Option<_>>()?;
        if factors.len() < 2 {
            return None;
        }
        let at = |all: &[Q], x: Q| {
            let mut all = all.iter().rev();
            all.try_fold(Q::ZERO, |sum, q| sum.times(x)?.plus(*q))
        };
        let mut terms = Vec::new();
        for (i, (factor, own)) in factors.iter().enumerate() {
            let root = own[0].minus().over(own[1])?;
            let mut below = count;
            for (j, (_, other)) in factors.iter().enumerate() {
                if i != j {
                    below = below.times(at(other, root)?)?;
                }
            }
            let term = Term {
                count: at(&top, root)?.over(below)?,
                decimal: false,
                bases: vec![(anew(factor), -1)],
            };
            terms.push(term.node());
        }
        terms.retain(|term| !term.is_zero());
        Some(Node::sum(terms))
    };
    if let Some(done) = fraction() {
        return Some(done);
    }
    if let (Some(top), Some(low)) = (product(true), product(false))
        && low.len() > 1
        && top.len() < low.len()
        && let Some(done) = apart(&top, &low, name)
    {
        return Some(done);
    }
    let mut below = body.bases.iter().filter(|(_, times)| *times < 0);
    if let (Some(low), None, Some(top)) = (below.next(), below.next(), product(true))
        && let Some(done) = sloped(&top, low, name)
    {
        return Some(done);
    }
    // Everything else goes to each term of a sum.
    let at = body.bases.iter().position(|(base, times)| *times == 1 && matches!(base.kind, Add(_)))?;
    let mut rest = body.clone();
    let (own, _) = rest.bases.remove(at);
    times(&own, &rest)
}

fn step(story: &mut Story, all: &[Node], name: &str) -> Result<(), Stuck> {
    // Sums come apart first, all of them at once.
    let mut next = story.now.clone();
    for area in all {
        let Area(inside, ..) = &area.kind else { continue };
        let Add(terms) = &inside.kind else { continue };
        let apart = terms.iter().map(|term| match &term.kind {
            Neg(a) => of((**a).clone(), name).minus(),
            _ => of(term.clone(), name),
        });
        next = next.swapped(area.id, &Node::sum(apart.collect()), true);
    }
    if next.key() != story.now.key() {
        story.add(
            next,
            Vec::new(),
            tr!("solve.slope.take_each_term_on_its_own"),
            tr!("solve.area.an_area_can_be_cut"),
        );
        return Ok(());
    }
    let mut groups: Vec<Group> = Vec::new();
    for area in all {
        let Area(inside, ..) = &area.kind else { continue };
        let Some(mut term) = Term::of(inside) else { continue };
        let Some(count) = term.degree(name).filter(|count| *count >= 0) else {
            continue;
        };
        let by = Q::new(1, i128::from(count) + 1).and_then(|by| term.count.times(by));
        let Some(by) = by else { continue };
        term.count = by;
        term.bases.retain(|(base, _)| !base.has(name));
        term.bases.push((Node::var(name), count + 1));
        let done = term.node();
        groups.push(group([area.id], [done.id]));
        next = next.swapped(area.id, &done, true);
    }
    if !groups.is_empty() {
        story.add(
            next,
            groups,
            tr!("solve.area.the_power_goes_up"),
            tr!("solve.area.backwards_from_the_slope"),
        );
        return Ok(());
    }
    let Some(Area(inside, ..)) = all.first().map(|area| &area.kind) else {
        return Err(unknown());
    };
    let term = Term::of(inside).ok_or_else(unknown)?;
    let (moving, still): (Vec<_>, Vec<_>) =
        (term.bases.iter().cloned()).partition(|(base, _)| base.has(name));
    let front = Term {
        bases: still,
        ..term
    };
    let body = Term {
        bases: moving.clone(),
        ..ONE
    };
    let shown = story.tex(&body.node());
    let (to, what, why) = if let Some(to) = known(&moving, name) {
        // It is shown the way it ends up.
        let to = match simplify(&to, story.style)?.pop() {
            Some(last) => last.after,
            None => to,
        };
        let what = tr!("solve.area.the_integral_of", term = shown, area = story.tex(&to));
        (to, what, tr!("solve.slope.a_rule_to_remember").into())
    } else if let Some((to, unit, slope)) = substituted(&body, name, story) {
        let unit = story.tex(&unit);
        let why = tr!("solve.area.its_slope_is_there", term = unit, slope = story.tex(&slope));
        (to, tr!("solve.area.treat_as_one_letter", term = unit), why)
    } else if let Some(to) = parts(&moving, name) {
        (
            to,
            tr!("solve.area.integrate_by_parts").into(),
            tr!("solve.area.the_product_rule_backwards").into(),
        )
    } else if let Some(to) = split(&body, name) {
        (
            of(to, name),
            tr!("solve.area.split_it_up").into(),
            tr!("solve.area.the_same_value_in_parts").into(),
        )
    } else if let Some((to, what, why)) = rewritten(&moving, name, story) {
        (of(to, name), what, why)
    } else if let Some(to) = completed(&body, name) {
        (
            of(to, name),
            tr!("solve.area.complete_the_square").into(),
            tr!("solve.area.the_letter_is_there_once").into(),
        )
    } else if changed(story, &all[0], &moving, &front, name)? {
        return Ok(());
    } else {
        return Err(unknown());
    };
    let to = times(&to, &front).ok_or_else(unknown)?;
    let after = story.now.swapped(all[0].id, &to, true);
    story.add(after, Vec::new(), what, why);
    Ok(())
}
