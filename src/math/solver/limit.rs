//! Limits, one rule at a time: by putting the number in, cancelling, dividing by the highest power,
//! limits everybody knows and derivatives.

use super::branch::put;
use super::exponents::logarithm;
use super::higher::{factored, without};
use super::node::Kind::*;
use super::node::{Node, Q, Side};
use super::simplify::{Stuck, anew, simple};
use super::slope::differentiate;
use super::term::{Term, powers, sum};
use super::write::decimal;
use super::{End, Story, UNKNOWN, alone, series};
use crate::interface::i18n::label;

fn unknown() -> Stuck {
    label(UNKNOWN).into()
}

pub(super) fn endless(minus: bool) -> Node {
    let node = Node::new(Fixed(r"\infty", f64::INFINITY));
    if minus { node.minus() } else { node }
}

/// Where a letter goes to, and from which side.
#[derive(Clone)]
struct Place {
    name: String,
    node: Node,
    to: f64,
    side: Side,
}

impl Place {
    fn of(name: &str, node: &Node, side: Side) -> Option<Self> {
        let to = node.value(&numbers)?;
        Some(Self { name: name.into(), node: node.clone(), to, side })
    }

    /// Whether something is above or below zero close to the place, if it stays on one side of it.
    fn sign(&self, node: &Node) -> Option<f64> {
        let ways: &[f64] = match (self.to.is_finite(), self.side) {
            (false, _) => &[1.0],
            (_, Side::Both) => &[1.0, -1.0],
            (_, Side::Above) => &[1.0],
            (_, Side::Below) => &[-1.0],
        };
        let mut sign = None;
        for way in ways {
            for small in [1e-3, 1e-5] {
                let x = if self.to.is_finite() { self.to + way * small } else { self.to.signum() / small };
                let of = |own: &str| if own == self.name { Some(x) } else { numbers(own) };
                let value = node.value(&of)?;
                if value.is_nan() || value == 0.0 {
                    continue;
                }
                if sign.is_some_and(|sign| sign != value.signum()) {
                    return None;
                }
                sign = Some(value.signum());
            }
        }
        sign
    }

    /// What something comes close to, as far as that can be told part by part. Nothing for forms
    /// such as zero over zero.
    fn tends(&self, node: &Node) -> Option<f64> {
        let go = |node: &Node| self.tends(node);
        let tiny = |value: f64, size: f64| if value.abs() < 1e-12 * size { 0.0 } else { value };
        let steep = |sign: Option<f64>| sign.map(|sign| sign * f64::INFINITY);
        if !node.has(&self.name) {
            return node.value(&numbers).filter(|value| !value.is_nan());
        }
        let value = match &node.kind {
            Var(_) => self.to,
            Add(all) => {
                let all = all.iter().map(go).collect::<Option<Vec<f64>>>()?;
                let size = all.iter().fold(0.0f64, |size, one| size.max(one.abs()));
                let sum = all.iter().sum::<f64>();
                if size.is_finite() { tiny(sum, size) } else { sum }
            }
            Neg(a) => -go(a)?,
            Mul(all) => all.iter().map(go).product::<Option<f64>>()?,
            Div(a, b) | Ratio(a, b) => match (go(a)?, go(b)?) {
                (0.0, 0.0) => return None,
                (_, 0.0) => steep(self.sign(node))?,
                (a, b) => a / b,
            },
            Pow(a, b) => match (go(a)?, go(b)?) {
                (1.0, up) if up.is_infinite() => return None,
                (base, 0.0) if base == 0.0 || base.is_infinite() => return None,
                (0.0, up) if up < 0.0 => steep(self.sign(node))?,
                (base, up) => base.powf(up),
            },
            Root(a, index) => {
                let inside = go(a)?;
                Node::new(Root(Box::new(Node::var("x")), *index)).value(&|_| Some(inside))?
            }
            Call(name @ ("ln" | "log"), a) => match go(a)? {
                0.0 if self.sign(a) == Some(1.0) => f64::NEG_INFINITY,
                inside => Node::new(Call(name, Box::new(Node::var("x")))).value(&|_| Some(inside))?,
            },
            Log(base, a) if !base.has(&self.name) => {
                let under = go(&Node::new(Call("ln", base.clone())))?;
                go(&Node::new(Call("ln", a.clone())))? / under
            }
            Call(name, a) => {
                let inside = go(a)?;
                let value = Node::new(Call(name, Box::new(Node::var("x")))).value(&|_| Some(inside))?;
                if value.is_finite() && value.abs() > 1e14 { steep(self.sign(node))? } else { tiny(value, 1.0) }
            }
            _ => return None,
        };
        (!value.is_nan()).then_some(value)
    }

    /// What a term is there, written down. It has to come close to a number.
    fn settled(&self, node: &Node) -> Option<Node> {
        if !node.has(&self.name) {
            return Some(anew(node));
        }
        if self.to.is_finite() && self.plain(node) {
            return Some(put(node, &Node::var(&*self.name).key(), &self.node));
        }
        let value = self.tends(node).filter(|value| value.is_finite())?;
        if value == 0.0 {
            return Some(Node::whole(0));
        }
        if node.parts().iter().any(|part| self.tends(part).is_none_or(f64::is_infinite)) {
            let half = std::f64::consts::FRAC_PI_2;
            if (value.abs() - half).abs() < 1e-12 {
                let pi = Node::new(Fixed(r"\pi", std::f64::consts::PI));
                let node = Node::over(pi, Node::whole(2));
                return Some(if value < 0.0 { node.minus() } else { node });
            }
            return (value.fract() == 0.0 && value.abs() < 1e6).then(|| Node::whole(value as i128));
        }
        let mut all = true;
        let next = node.with(&mut |part| {
            self.settled(part).unwrap_or_else(|| {
                all = false;
                part.clone()
            })
        });
        all.then(|| anew(&next))
    }

    /// Whether every part has a value of its own there.
    fn plain(&self, node: &Node) -> bool {
        self.tends(node).is_some_and(f64::is_finite)
            && node.parts().into_iter().all(|part| self.plain(part))
    }

    /// The limit of something else at the same place.
    fn limit(&self, node: Node) -> Node {
        Node::new(Limit(Box::new(node), self.name.clone(), Box::new(self.node.clone()), self.side))
    }

    fn has(&self, node: &Node) -> bool {
        node.has(&self.name)
    }
}

/// Letters that go nowhere can be any number, and so the rules are chosen with these.
fn numbers(name: &str) -> Option<f64> {
    let sum: u32 = name.bytes().map(u32::from).sum();
    Some(1.2345 + f64::from(sum % 37) * 0.0713)
}

/// A step from one form of a limit to the next: what stands for the whole limit then.
struct Turn {
    to: Node,
    what: String,
    why: String,
}

fn turn(to: Node, what: impl Into<String>, why: impl Into<String>) -> Option<Turn> {
    Some(Turn { to, what: what.into(), why: why.into() })
}

/// The first limit without another one inside.
fn innermost(node: &Node) -> Option<Node> {
    let inside = node.parts().into_iter().find_map(innermost);
    inside.or_else(|| matches!(node.kind, Limit(..)).then(|| node.clone()))
}

/// Whether there is nothing else to work out than limits.
pub(super) fn only(node: &Node) -> bool {
    let other = |node: &Node| matches!(node.kind, Slope(..) | Area(..) | Sum(..) | Reach(..));
    node.any(&|node| matches!(node.kind, Limit(..))) && !node.any(&other)
}

pub(super) fn limits(story: &mut Story) -> Result<End, Stuck> {
    let mut tidy = false;
    let mut rounds = 0;
    for _ in 0..40 {
        let Some(limit) = innermost(&story.now) else {
            return finish(story);
        };
        let Limit(inside, name, to, side) = &limit.kind else {
            return Err(unknown());
        };
        let place = Place::of(name, to, *side).ok_or_else(unknown)?;
        let others = inside.letters().iter().any(|own| own != name);
        let set = |story: &mut Story, turn: Turn| {
            let after = story.now.swapped(limit.id, &turn.to, true);
            story.add(after, Vec::new(), turn.what, turn.why);
        };
        match place.tends(inside) {
            Some(value) if value.is_infinite() => {
                // Which way it goes may depend on what the other letters are.
                if others {
                    return Err(unknown());
                }
                let to = endless(value < 0.0);
                let what = tr!("solve.limit.it_goes_to", value = story.tex(&to));
                let why = if place.to.is_finite() {
                    tr!("solve.limit.divided_by_nearly_nothing")
                } else {
                    tr!("solve.limit.it_grows_beyond")
                };
                set(story, Turn { to, what, why: why.into() });
                continue;
            }
            Some(_) => {
                let to = place.settled(inside).ok_or_else(unknown)?;
                let (what, why) = if place.to.is_finite() {
                    let point = story.tex(&super::equation::is(name, place.node.clone()));
                    let why = tr!("solve.limit.nothing_jumps_there");
                    (tr!("solve.limit.put_it_in", point = point), why)
                } else {
                    let what = tr!("solve.limit.leave_out_what_shrinks").to_owned();
                    (what, tr!("solve.limit.a_share_of_something_endless"))
                };
                set(story, Turn { to, what, why: why.into() });
                continue;
            }
            None => {}
        }
        if !std::mem::replace(&mut tidy, true) {
            let before = story.now.key();
            story.simplify()?;
            if story.now.key() != before {
                continue;
            }
        }
        // It goes up and down for ever and settles nowhere.
        if let Call("sin" | "cos", angle) = &inside.kind
            && let side = if *side == Side::Both { Side::Above } else { *side }
            && (Place { side, ..place.clone() }).tends(angle).is_some_and(f64::is_infinite)
        {
            return Ok(End::Never(tr!("solve.limit.it_swings").into()));
        }
        if let Some(size) = hidden(inside, &place) {
            if *side != Side::Both {
                let Call(_, own) = &size.kind else { return Err(unknown()) };
                let minus = place.sign(own).ok_or_else(unknown)? < 0.0;
                let own = if minus { (**own).clone().minus() } else { (**own).clone() };
                let what = tr!("solve.limit.there_it_is", size = story.tex(&size), term = story.tex(&own));
                let to = put(&limit, &size.key(), &own);
                set(story, Turn { to, what, why: tr!("solve.limit.the_sign_is_known").into() });
                continue;
            }
            // Each side by itself, as the sign is another one there.
            let mut ends = Vec::new();
            for side in [Side::Below, Side::Above] {
                let own = Limit(inside.clone(), name.clone(), to.clone(), side);
                let mut own = Story::new(&Node::new(own), story.style);
                own.deep = story.deep;
                own.deeper()?;
                match limits(&mut own)? {
                    End::Done(_) => ends.push(own.now),
                    _ => return Err(unknown()),
                }
            }
            let [left, right] = [&ends[0], &ends[1]].map(|end| story.tex(end));
            if left != right {
                return Ok(End::Never(tr!("solve.limit.the_sides_differ", left = left, right = right)));
            }
            let why = tr!("solve.limit.both_sides_give", value = left);
            set(story, Turn { to: ends.remove(0), what: tr!("solve.limit.look_at_both_sides").into(), why });
            continue;
        }
        if place.to.is_finite() && *side == Side::Both {
            let sides = [Side::Below, Side::Above].map(|side| {
                let place = Place { side, ..place.clone() };
                let value = place.tends(inside)?;
                let node = if value.is_infinite() { endless(value < 0.0) } else { place.settled(inside)? };
                Some((value, story.tex(&simple(&node, story.style).ok()?)))
            });
            if let [Some((low, left)), Some((high, right))] = &sides
                && low != high
                && !others
            {
                let note = tr!("solve.limit.the_sides_differ", left = left, right = right);
                return Ok(End::Never(note));
            }
        }
        if let Some(turn) = rule(inside, &place, story)? {
            set(story, turn);
            continue;
        }
        let Div(top, low) = &inside.kind else {
            return Err(unknown());
        };
        let ends = [place.tends(top), place.tends(low)];
        let fits = ends == [Some(0.0); 2]
            || ends.iter().all(|end| end.is_some_and(f64::is_infinite));
        rounds += 1;
        if !fits || rounds > 5 {
            return Err(unknown());
        }
        let slope = |node: &Node| Node::new(Slope(Box::new(node.clone()), name.clone(), false));
        let to = place.limit(Node::over(slope(top), slope(low)));
        let why = tr!("solve.limit.whoever_is_faster").to_owned();
        set(story, Turn { to, what: tr!("solve.limit.use_l_hopital").into(), why });
        differentiate(story, name)?;
    }
    Err(unknown())
}

/// The first absolute value of something that is zero at the place, where its sign may change.
fn hidden(node: &Node, place: &Place) -> Option<Node> {
    match &node.kind {
        Call("abs", inside) if place.to.is_finite() && place.tends(inside) == Some(0.0) => {
            Some(node.clone())
        }
        _ => node.parts().into_iter().find_map(|part| hidden(part, place)),
    }
}

/// Works out what is left once all limits are known.
fn finish(story: &mut Story) -> Result<End, Stuck> {
    let far = |node: &Node| matches!(node.kind, Fixed(_, value) if value.is_infinite());
    if story.now.any(&far) {
        let bare = match &story.now.kind {
            Neg(a) => far(a),
            _ => far(&story.now),
        };
        if !bare {
            let place = Place { name: String::new(), node: Node::whole(0), to: 0.0, side: Side::Both };
            // Any letter in there could turn it around.
            if !story.now.letters().is_empty() {
                return Err(unknown());
            }
            // With no letter in it `tends` only takes its value, so its parts are asked for.
            let value = worth(&story.now, &place).ok_or_else(unknown)?;
            let node = match value {
                value if value.is_infinite() => endless(value < 0.0),
                0.0 => Node::whole(0),
                _ => return Err(unknown()),
            };
            let what = tr!("solve.limit.it_goes_to", value = story.tex(&node));
            story.add(node, Vec::new(), what, tr!("solve.limit.it_grows_beyond"));
        }
        return Ok(End::Done(None));
    }
    story.simplify()?;
    let value = story.now.value(&|_| None).filter(|_| story.now.plain().is_none());
    let near = value.and_then(|value| Q::new((value * 1000.0).round() as i128, 1000));
    Ok(End::Done(near.map(|near| {
        tr!("solve.clear.that_is_about", answers = format!("${}$", decimal(near, story.style)))
    })))
}

/// The value of something with an endless part, or nothing where that has none.
fn worth(node: &Node, place: &Place) -> Option<f64> {
    let go = |node: &Node| worth(node, place);
    let value = match &node.kind {
        Add(all) => all.iter().map(go).sum::<Option<f64>>()?,
        Mul(all) => all.iter().map(go).product::<Option<f64>>()?,
        Neg(a) => -go(a)?,
        Div(a, b) if go(b)? != 0.0 => go(a)? / go(b)?,
        Pow(a, b) if go(a)? > 0.0 && go(a)? != 1.0 => go(a)?.powf(go(b)?),
        _ => node.value(&|_| None)?,
    };
    (!value.is_nan()).then_some(value)
}

/// Whether something stays between two numbers, wherever its letter goes.
fn bounded(node: &Node, place: &Place) -> bool {
    match &node.kind {
        Call("sin" | "cos" | "arctan" | "tanh" | "arcsin" | "arccos" | "arccot", _) => true,
        Neg(a) => bounded(a, place),
        Add(all) | Mul(all) => all.iter().all(|one| bounded(one, place)),
        Pow(a, b) => b.plain().is_some_and(|q| q.top > 0 && q.is_whole()) && bounded(a, place),
        _ => !place.has(node) || place.tends(node).is_some_and(f64::is_finite),
    }
}

fn rule(node: &Node, place: &Place, story: &Story) -> Result<Option<Turn>, Stuck> {
    if let Neg(a) = &node.kind {
        let turned = |turn: Turn| Turn { to: turn.to.minus(), ..turn };
        if let Some(done) = rule(a, place, story)? {
            return Ok(Some(turned(done)));
        }
        return Ok(turn(
            place.limit((**a).clone()).minus(),
            tr!("solve.slope.the_minus_stays_in_front"),
            tr!("solve.limit.sums_go_apart"),
        ));
    }
    if let Some(done) = squeezed(node, place) {
        return Ok(Some(done));
    }
    if place.to.is_infinite()
        && matches!(node.kind, Mul(_) | Div(..))
        && let Some(done) = famous(node, place, story)?
    {
        return Ok(Some(done));
    }
    Ok(match &node.kind {
        Add(terms) => {
            if place.to.is_infinite()
                && let Some(to) = highest(terms, place)
            {
                return Ok(turn(
                    place.limit(to),
                    tr!("solve.limit.pull_out_the_highest_power"),
                    tr!("solve.limit.it_decides_alone"),
                ));
            }
            if place.to.is_infinite()
                && let Some(to) = fastest(terms, place)
            {
                let what = tr!("solve.limit.grows_fastest", term = story.tex(&to));
                return Ok(turn(place.limit(to), what, tr!("solve.limit.it_decides_alone")));
            }
            let ends: Vec<Option<f64>> = terms.iter().map(|term| place.tends(term)).collect();
            if ends.iter().filter(|end| end.is_none_or(f64::is_infinite)).count() == 1 {
                let all = terms.iter().map(|term| match &term.kind {
                    Neg(a) => place.limit((**a).clone()).minus(),
                    _ => place.limit(term.clone()),
                });
                return Ok(turn(
                    Node::sum(all.collect()),
                    tr!("solve.slope.take_each_term_on_its_own"),
                    tr!("solve.limit.sums_go_apart"),
                ));
            }
            if let Some(to) = joined(terms) {
                return Ok(turn(
                    place.limit(to),
                    tr!("solve.simplify.write_it_as_one_fraction"),
                    tr!("solve.limit.then_we_can_compare"),
                ));
            }
            match conjugate(node, place, story)? {
                Some((top, low)) => turn(
                    place.limit(Node::over(top, low)),
                    tr!("solve.limit.multiply_by_the_sum"),
                    tr!("solve.limit.the_root_disappears"),
                ),
                None => None,
            }
        }
        Mul(_) => {
            let term = Term::of(node).ok_or_else(unknown)?;
            let whole = term.node();
            if matches!(whole.kind, Div(..) | Neg(_)) && whole.key() != node.key() {
                return Ok(turn(place.limit(whole), tr!("solve.simplify.write_it_as_a_fraction"), tr!("solve.limit.then_we_can_compare")));
            }
            // What goes to zero or grows as a power goes below the bar, and turns around there.
            let (mut top, mut low) = (term.with(term.count), Vec::new());
            let falls = |base: &Node| match &base.kind {
                Pow(own, up) if !place.has(own) => {
                    place.tends(base) == Some(0.0) && matches!(own.kind, Fixed("e", _)) && place.has(up)
                }
                _ => false,
            };
            let at = (term.bases.iter().position(|(base, _)| falls(base)))
                .or_else(|| term.bases.iter().position(|(base, _)| alone(base, &place.name)))
                .or_else(|| term.bases.iter().position(|(base, _)| matches!(base.kind, Root(..)) && place.has(base)));
            let Some(at) = at.filter(|_| term.bases.len() > 1) else {
                return Ok(None);
            };
            let (base, times) = top.bases.remove(at);
            low.push(match &base.kind {
                Pow(own, up) => {
                    let up = simple(&up.clone().minus(), story.style)?;
                    Node::power(anew(own), up)
                }
                _ => Node::over(Node::whole(1), match times {
                    1 => base,
                    _ => Node::power(base, Node::whole(times.into())),
                }),
            });
            turn(
                place.limit(Node::over(top.node(), Node::product(low))),
                tr!("solve.simplify.write_it_as_a_fraction"),
                tr!("solve.limit.then_we_can_compare"),
            )
        }
        Div(top, low) => fraction(node, top, low, place, story)?,
        Pow(base, up) if place.has(up) && place.has(base) => {
            let e = Node::new(Fixed("e", std::f64::consts::E));
            let own = Node::product(vec![(**up).clone(), logarithm(&e, (**base).clone())]);
            turn(
                Node::power(e, place.limit(own)),
                tr!("solve.limit.write_it_as_a_power_of_e"),
                tr!("solve.limit.then_only_the_exponent_moves"),
            )
        }
        // The function has no jumps, so what is inside can be looked at first.
        Pow(base, up) if !place.has(up) => {
            inside(Node::power(place.limit((**base).clone()), (**up).clone()))
        }
        Pow(base, up) => inside(Node::power((**base).clone(), place.limit((**up).clone()))),
        Root(a, index) => inside(Node::new(Root(Box::new(place.limit((**a).clone())), *index))),
        Call(name, a) => inside(Node::new(Call(name, Box::new(place.limit((**a).clone()))))),
        _ => None,
    })
}

fn inside(to: Node) -> Option<Turn> {
    turn(to, tr!("solve.limit.look_inside_first"), tr!("solve.limit.nothing_jumps_there"))
}

/// Something between two numbers times something that shrinks to nothing.
fn squeezed(node: &Node, place: &Place) -> Option<Turn> {
    let term = Term::of(node)?;
    let (still, moving): (Vec<_>, Vec<_>) = term.bases.iter().cloned().partition(|(base, times)| {
        *times > 0 && place.has(base) && place.tends(base).is_none() && bounded(base, place)
    });
    let rest = Term { bases: moving, ..term.clone() };
    (!still.is_empty() && place.tends(&rest.node()) == Some(0.0)).then(|| Turn {
        to: Node::whole(0),
        what: tr!("solve.limit.it_is_squeezed").into(),
        why: tr!("solve.limit.one_part_stays_bounded").into(),
    })
}

/// The power of the letter a term grows with, if that is all it does.
fn degree(term: &Node, place: &Place) -> Option<Q> {
    let mut all = Q::ZERO;
    for (base, times) in Term::of(term)?.bases {
        let own = match &base.kind {
            _ if !place.has(&base) => continue,
            Var(_) => Q::ONE,
            Root(inside, index) => largest(&inside.terms(), place)?.over(Q::whole((*index).into()))?,
            _ => return None,
        };
        all = all.plus(own.times(Q::whole(times.into()))?)?;
    }
    Some(all)
}

fn largest(terms: &[Node], place: &Place) -> Option<Q> {
    let all = terms.iter().map(|term| degree(term, place)).collect::<Option<Vec<Q>>>()?;
    all.into_iter().max_by(|a, b| a.value().total_cmp(&b.value()))
}

/// Every term divided by a power of the letter.
fn shared(node: &Node, by: i64, place: &Place) -> Option<Node> {
    let letter = Node::var(&*place.name);
    let less = |term: &Term, by: i64| {
        term.times(&Term { count: Q::ONE, decimal: false, bases: vec![(letter.clone(), -by)] })
    };
    let terms = node.terms();
    let all = terms.iter().map(|term| {
        let mut own = Term::of(term)?;
        let root = own.bases.iter().position(|(base, times)| {
            matches!(base.kind, Root(..)) && place.has(base) && *times == 1
        });
        // Under a root it is divided by as many powers more.
        if let Some(at) = root
            && let Root(inside, index) = own.bases[at].0.kind.clone()
            && inside.terms().len() > 1
        {
            let count = i64::from(index);
            let deep = degree(&own.bases[at].0, place)?;
            let deep = i64::try_from(deep.top).ok().filter(|_| deep.is_whole())?;
            let within = shared(&inside, deep * count, place)?;
            own.bases[at].0 = Node::new(Root(Box::new(within), index));
            if place.to < 0.0 && index % 2 == 0 && deep % 2 != 0 {
                own.count = own.count.minus();
            }
            return Some(less(&own, by - deep)?.node());
        }
        Some(less(&own, by)?.node())
    });
    Some(Node::sum(all.collect::<Option<_>>()?))
}

/// A sum of powers with the highest one in front.
fn highest(terms: &[Node], place: &Place) -> Option<Node> {
    if terms.iter().any(|term| term.any(&|part| matches!(part.kind, Root(..)))) {
        return None;
    }
    let most = largest(terms, place).filter(|q| q.is_whole() && q.top > 0)?;
    let times = i64::try_from(most.top).ok()?;
    let rest = shared(&Node::sum(terms.to_vec()), times, place)?;
    let letter = Node::var(&*place.name);
    let front = if times == 1 { letter } else { Node::power(letter, Node::whole(times.into())) };
    Some(Node::product(vec![front, rest]))
}

/// The term of a sum next to which all others are nothing in the end.
fn fastest(terms: &[Node], place: &Place) -> Option<Node> {
    let less = |term: &Node, than: &Node| {
        let share = Node::over(term.clone(), than.clone());
        series::limit(&share, &place.name, &place.node, place.side, &numbers) == Some(0.0)
            || series::nears(&share, &place.name, &place.node, place.side, &numbers, 0.0)
    };
    let first = terms.iter().find(|one| {
        terms.iter().all(|other| other.id == one.id || less(other, one))
    })?;
    place.tends(first).is_some_and(f64::is_infinite).then(|| first.clone())
}

/// Several fractions as one.
fn joined(terms: &[Node]) -> Option<Node> {
    let all = terms.iter().map(Term::of).collect::<Option<Vec<_>>>()?;
    let mut low = Term { count: Q::ONE, decimal: false, bases: Vec::new() };
    for term in &all {
        for (base, times) in term.bases.iter().filter(|(_, times)| *times < 0) {
            match low.bases.iter_mut().find(|(own, _)| own.key() == base.key()) {
                Some((_, own)) => *own = (*own).max(-times),
                None => low.bases.push((base.clone(), -times)),
            }
        }
    }
    if low.bases.is_empty() {
        return None;
    }
    let tops = all.iter().map(|term| Some(term.times(&low)?.node()));
    Some(Node::over(Node::sum(tops.collect::<Option<_>>()?), low.node()))
}

/// Two terms with a root, as a fraction without it: `a-b` is `(a²-b²)/(a+b)`.
fn conjugate(node: &Node, place: &Place, story: &Story) -> Result<Option<(Node, Node)>, Stuck> {
    let Add(terms) = &node.kind else {
        return Ok(None);
    };
    let [a, b] = &terms[..] else { return Ok(None) };
    let rooted = |term: &Node| {
        Term::of(term).is_some_and(|term| {
            let own = |(base, _): &(Node, i64)| matches!(base.kind, Root(_, 2)) && place.has(base);
            term.bases.iter().any(own)
        })
    };
    if !rooted(a) && !rooted(b) {
        return Ok(None);
    }
    let square = |term: &Node| Node::power(term.clone(), Node::whole(2));
    let top = Node::sum(vec![square(a), square(b).minus()]);
    let low = Node::sum(vec![anew(a), anew(b).minus()]);
    Ok(Some((simple(&top, story.style)?, low)))
}

/// A product with every sum in it taken apart into its factors.
fn apart(node: &Node, name: &str) -> Option<Term> {
    let mut all = Term { count: Q::ONE, decimal: false, bases: Vec::new() };
    let own = Term::of(node)?;
    all.count = own.count;
    for (base, times) in own.bases {
        let split = matches!(base.kind, Add(_)).then(|| factored(&base, name)).flatten();
        let (count, parts) = split.unwrap_or((Q::ONE, vec![(base, 1)]));
        all.count = all.count.times(count.power(times)?)?;
        for (part, own) in parts {
            all = all.times(&Term { count: Q::ONE, decimal: false, bases: vec![(part, own * times)] })?;
        }
    }
    Some(all)
}

fn fraction(
    node: &Node,
    top: &Node,
    low: &Node,
    place: &Place,
    story: &Story,
) -> Result<Option<Turn>, Stuck> {
    let name = &*place.name;
    let ends = (place.tends(top), place.tends(low));
    if place.to.is_infinite() {
        let most = largest(&low.terms(), place).filter(|q| q.is_whole() && q.top > 0);
        let whole = largest(&top.terms(), place).is_some();
        let Some(most) = most.filter(|_| whole).and_then(|q| i64::try_from(q.top).ok()) else {
            return Ok(None);
        };
        let both = shared(top, most, place).zip(shared(low, most, place));
        let letter = Node::var(name);
        let by = if most == 1 { letter } else { Node::power(letter, Node::whole(most.into())) };
        return Ok(both.and_then(|(top, low)| {
            turn(
                place.limit(Node::over(top, low)),
                tr!("solve.limit.divide_by_the_highest_power", power = story.tex(&by)),
                tr!("solve.limit.then_most_terms_shrink"),
            )
        }));
    }
    if ends != (Some(0.0), Some(0.0)) {
        return Ok(None);
    }
    // Both are zero there, so both have the same factor.
    if let (Some(point), Some(above), Some(below)) = (place.node.plain(), powers(top, name), powers(low, name))
        && let (Some(above), Some(below)) = (without(&above, point), without(&below, point))
    {
        let factor = sum(&[point.minus(), Q::ONE], name, false);
        let rest = |all: &[Q]| sum(all, name, false);
        let twice = |all: &[Q]| match rest(all) {
            one if one.plain() == Some(Q::ONE) => anew(&factor),
            one => Node::product(vec![anew(&factor), one]),
        };
        let split = Node::over(twice(&above), twice(&below));
        if split.key() != node.key() {
            return Ok(turn(
                place.limit(split),
                tr!("solve.limit.split_off_a_factor", factor = story.tex(&factor)),
                tr!("solve.limit.zero_means_a_factor"),
            ));
        }
        let next = match rest(&below) {
            one if one.plain() == Some(Q::ONE) => rest(&above),
            low => Node::over(rest(&above), low),
        };
        return Ok(turn(
            place.limit(next),
            tr!("solve.simplify.cancel_what_top_and_bottom_share"),
            tr!("solve.limit.it_never_gets_there"),
        ));
    }
    if let Some(whole) = apart(node, name) {
        let gone = |node: &Node| Term::of(node).map_or(0, |term| {
            let own = term.bases.iter().filter(|(base, _)| place.has(base));
            own.map(|(_, times)| times.abs()).sum::<i64>()
        });
        let next = whole.node();
        let many = |side: &Node| apart(side, name).map_or(0, |term| gone(&term.node()));
        if gone(&next) < many(top) + many(low) {
            return Ok(turn(
                place.limit(next),
                tr!("solve.simplify.cancel_what_top_and_bottom_share"),
                tr!("solve.limit.it_never_gets_there"),
            ));
        }
    }
    if let Some(done) = famous(node, place, story)? {
        return Ok(Some(done));
    }
    for (side, other, above) in [(top, low, true), (low, top, false)] {
        if let Some((free, by)) = conjugate(side, place, story)? {
            let other = Node::product(vec![other.clone(), by]);
            let next = if above { Node::over(free, other) } else { Node::over(other, free) };
            return Ok(turn(
                place.limit(next),
                tr!("solve.limit.multiply_by_the_sum"),
                tr!("solve.limit.the_root_disappears"),
            ));
        }
    }
    Ok(None)
}

/// A limit everybody has to know, such as that of `sin(u)/u`, with a number in front.
fn famous(node: &Node, place: &Place, story: &Story) -> Result<Option<Turn>, Stuck> {
    let term = Term::of(node).ok_or_else(unknown)?;
    for (base, times) in &term.bases {
        if *times != 1 {
            continue;
        }
        let small = match &base.kind {
            Call("sin" | "tan" | "arcsin" | "arctan", u) => (**u).clone(),
            Call("ln", inside) => {
                simple(&Node::sum(vec![(**inside).clone(), Node::whole(1).minus()]), story.style)?
            }
            Add(all) => match &all[..] {
                [one, less] if less.plain() == Some(Q::ONE.minus()) => match &one.kind {
                    Pow(e, up) if matches!(e.kind, Fixed("e", _)) => (**up).clone(),
                    _ => continue,
                },
                _ => continue,
            },
            _ => continue,
        };
        if place.tends(&small) != Some(0.0) {
            continue;
        }
        let mut rest = term.clone();
        rest.bases.retain(|(own, _)| own.key() != base.key());
        let Some(rest) = Term::of(&small).and_then(|small| rest.times(&small)) else {
            continue;
        };
        if place.has(&rest.node()) {
            continue;
        }
        let known = Node::over(base.clone(), small.clone());
        if rest.count != Q::ONE || !rest.bases.is_empty() {
            return Ok(turn(
                Node::product(vec![rest.node(), place.limit(known)]),
                tr!("solve.limit.make_the_bottom_match"),
                tr!("solve.limit.sums_go_apart"),
            ));
        }
        let what = tr!("solve.limit.use_the_known_limit", term = story.tex(&known));
        return Ok(turn(Node::whole(1), what, tr!("solve.limit.close_to_zero_they_are_alike")));
    }
    Ok(None)
}
