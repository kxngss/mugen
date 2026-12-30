//! Exact values of long sums: arithmetic, geometric and telescoping ones, and those of powers.

use super::branch::put;
use super::check::same;
use super::limit::endless;
use super::node::Kind::*;
use super::node::{Node, Q};
use super::simplify::{Stuck, anew, simple};
use super::term::{Term, line, powers, sum};
use super::write::decimal;
use super::{End, Story, UNKNOWN, area, fractions, series};
use crate::interface::i18n::label;

fn unknown() -> Stuck {
    label(UNKNOWN).into()
}

/// Whether there is nothing else to work out than long sums.
pub(super) fn only(node: &Node) -> bool {
    let other = |node: &Node| matches!(node.kind, Slope(..) | Area(..) | Limit(..) | Reach(..));
    node.any(&|node| matches!(node.kind, Sum(..))) && !node.any(&other)
}

/// The first sum without another one inside.
fn innermost(node: &Node) -> Option<Node> {
    let inside = node.parts().into_iter().find_map(innermost);
    inside.or_else(|| matches!(node.kind, Sum(..)).then(|| node.clone()))
}

fn whole(q: Q) -> Node {
    Node::number(q, false)
}

struct Turn {
    to: Node,
    what: String,
    why: String,
    /// Whether it is one of the formulas for powers.
    known: bool,
}

fn turn(to: Node, what: impl Into<String>, why: impl Into<String>) -> Option<Turn> {
    Some(Turn { to, what: what.into(), why: why.into(), known: false })
}

pub(super) fn sums(story: &mut Story) -> Result<End, Stuck> {
    // Whether there is nothing but a formula everybody knows by the way it is written.
    let mut known = false;
    for _ in 0..30 {
        let Some(one) = innermost(&story.now) else {
            let far = |node: &Node| matches!(node.kind, Fixed(_, size) if size.is_infinite());
            if story.now.any(&far) {
                return if far(&story.now) { Ok(End::Done(None)) } else { Err(unknown()) };
            }
            if known && !story.now.letters().is_empty() {
                return Ok(End::Done(None));
            }
            story.simplify()?;
            let value = story.now.value(&|_| None).filter(|_| story.now.plain().is_none());
            let near = value.and_then(|value| Q::new((value * 1000.0).round() as i128, 1000));
            return Ok(End::Done(near.map(|near| {
                let answers = format!("${}$", decimal(near, story.style));
                tr!("solve.clear.that_is_about", answers = answers)
            })));
        };
        let Sum(inside, name, ends) = &one.kind else {
            return Err(unknown());
        };
        let long = Long { inside, name, ends };
        if let Some(why) = long.grows(story) {
            return Ok(End::Never(why));
        }
        let found = long.geometric(story)?;
        let found = match found {
            Some(turn) => Some(turn),
            None => long.next(story)?,
        };
        let found = found.ok_or_else(unknown)?;
        let after = story.now.swapped(one.id, &found.to, true);
        if after.key() == story.now.key() {
            return Err(unknown());
        }
        known = found.known && one.id == story.now.id && matches!(ends[1].kind, Var(_));
        story.add(after, Vec::new(), found.what, found.why);
    }
    Err(unknown())
}

struct Long<'a> {
    inside: &'a Node,
    name: &'a str,
    ends: &'a [Node; 2],
}

impl Long<'_> {
    fn is_endless(&self) -> bool {
        self.ends[1].value(&|_| None).is_some_and(f64::is_infinite)
    }

    /// The same sum of something else.
    fn of(&self, inside: Node) -> Node {
        let ends = Box::new(self.ends.each_ref().map(anew));
        Node::new(Sum(Box::new(inside), self.name.into(), ends))
    }

    fn from_to(&self, inside: Node, low: Node, high: Node) -> Node {
        Node::new(Sum(Box::new(inside), self.name.into(), Box::new([low, high])))
    }

    /// A copy with something in the place of the letter.
    fn at(&self, node: &Node, place: &Node) -> Node {
        anew(&put(node, &Node::var(self.name).key(), place))
    }

    /// How many terms there are.
    fn count(&self) -> Node {
        let [low, high] = self.ends.each_ref().map(anew);
        Node::sum(vec![high, low.minus(), Node::whole(1)])
    }

    /// Why it has no value, if its terms do not get smaller.
    fn grows(&self, story: &Story) -> Option<String> {
        let sum = self.of(anew(self.inside));
        let grows = self.is_endless() && series::shrinks(&sum, &|_| None) == Some(false);
        grows.then(|| tr!("solve.sums.the_terms_do_not_shrink", term = story.tex(self.inside)))
    }

    /// A sum in which every term is the last one times the same number.
    fn geometric(&self, story: &Story) -> Result<Option<Turn>, Stuck> {
        if !self.inside.any(&|node| matches!(&node.kind, Pow(_, up) if up.has(self.name))) {
            return Ok(None);
        }
        let Some(term) = Term::of(self.inside) else { return Ok(None) };
        // The number that is taken to a power, and how much the exponent grows.
        let mut ratio = Vec::new();
        for (base, times) in term.bases.iter().filter(|(base, _)| base.has(self.name)) {
            let Pow(own, up) = &base.kind else { return Ok(None) };
            let Some((rate, _)) = line(up, self.name) else { return Ok(None) };
            let rate = rate.times(&Term { count: Q::whole((*times).into()), ..rate.power(0).ok_or_else(unknown)? });
            let rate = rate.filter(|rate| rate.bases.is_empty() && rate.count.is_whole());
            let Some(rate) = rate.filter(|_| !own.has(self.name)) else { return Ok(None) };
            ratio.push(Node::power((**own).clone(), whole(rate.count)));
        }
        let ratio = simple(&Node::product(ratio), story.style)?;
        if ratio.plain() == Some(Q::ONE) {
            return Ok(None);
        }
        let first = simple(&self.at(self.inside, &self.ends[0]), story.style)?;
        let below = Node::sum(vec![Node::whole(1), anew(&ratio).minus()]);
        let share = story.tex(&ratio);
        let what = tr!("solve.sums.geometric", first = story.tex(&first), ratio = share);
        if self.is_endless() {
            let Some(size) = ratio.value(&|_| None) else {
                return Ok(None);
            };
            if size.abs() >= 1.0 {
                return Ok(None);
            }
            return Ok(turn(Node::over(first, below), what, tr!("solve.sums.geometric_without_an_end")));
        }
        let left = Node::sum(vec![Node::whole(1), Node::power(ratio, simple(&self.count(), story.style)?).minus()]);
        let to = Node::product(vec![first, Node::over(left, below)]);
        Ok(turn(to, what, tr!("solve.sums.geometric_with_an_end")))
    }

    fn next(&self, story: &Story) -> Result<Option<Turn>, Stuck> {
        let name = self.name;
        if !self.inside.has(name) {
            if self.is_endless() {
                return Ok(None);
            }
            let to = Node::product(vec![anew(self.inside), simple(&self.count(), story.style)?]);
            return Ok(turn(to, tr!("solve.sums.the_same_every_time"), tr!("solve.sums.count_the_terms")));
        }
        if let Some(done) = self.telescoping(story)? {
            return Ok(Some(done));
        }
        if self.is_endless() {
            return self.apart();
        }
        // A sum of powers. With the letter only once in it, first and last are enough.
        if let Some((_, rest)) = line(self.inside, name)
            && !matches!(self.inside.kind, Var(_))
            && !rest.is_empty()
        {
            let [first, last] = self.ends.each_ref().map(|end| simple(&self.at(self.inside, end), story.style));
            let (first, last) = (first?, last?);
            let what = tr!("solve.sums.arithmetic", first = story.tex(&first), last = story.tex(&last));
            let count = simple(&self.count(), story.style)?;
            let to = Node::over(Node::product(vec![count, Node::sum(vec![first, last])]), Node::whole(2));
            return Ok(turn(to, what, tr!("solve.sums.first_and_last")));
        }
        let term = Term::of(self.inside).ok_or_else(unknown)?;
        let Some(degree) = term.degree(name) else {
            return self.apart();
        };
        let one = Term { count: Q::ONE, decimal: false, bases: vec![(Node::var(name), degree)] };
        let front = one.power(-1).and_then(|by| term.times(&by)).ok_or_else(unknown)?;
        if front.count != Q::ONE || !front.bases.is_empty() {
            return Ok(turn(
                Node::product(vec![front.node(), self.of(one.node())]),
                tr!("solve.slope.the_factor_stays_in_front"),
                tr!("solve.sums.the_order_does_not_matter"),
            ));
        }
        if !(1..=3).contains(&degree) {
            return Ok(None);
        }
        // The rules begin at one.
        let low = &self.ends[0];
        match low.plain() {
            Some(Q::ONE) => {}
            Some(Q::ZERO) => {
                return Ok(turn(
                    self.from_to(anew(self.inside), Node::whole(1), anew(&self.ends[1])),
                    tr!("solve.sums.begin_at_one"),
                    tr!("solve.sums.the_first_term_is_nothing"),
                ));
            }
            Some(q) if q.is_whole() && q.top > 1 => {
                let to = Node::sum(vec![
                    self.from_to(anew(self.inside), Node::whole(1), anew(&self.ends[1])),
                    self.from_to(anew(self.inside), Node::whole(1), Node::whole(q.top - 1)).minus(),
                ]);
                return Ok(turn(to, tr!("solve.sums.begin_at_one"), tr!("solve.sums.take_away_the_first_ones")));
            }
            _ => return Ok(None),
        }
        let n = || anew(&self.ends[1]);
        let more = |times: i128| {
            let own = if times == 1 { n() } else { Node::product(vec![Node::whole(times), n()]) };
            Node::sum(vec![own, Node::whole(1)])
        };
        let half = || Node::over(Node::product(vec![n(), more(1)]), Node::whole(2));
        let (to, rule) = match degree {
            1 => (half(), r"\sum_{k=1}^{n}k=\frac{n(n+1)}{2}"),
            2 => (
                Node::over(Node::product(vec![n(), more(1), more(2)]), Node::whole(6)),
                r"\sum_{k=1}^{n}k^2=\frac{n(n+1)(2n+1)}{6}",
            ),
            _ => (
                Node::power(half(), Node::whole(2)),
                r"\sum_{k=1}^{n}k^3=\left(\frac{n(n+1)}{2}\right)^2",
            ),
        };
        let what = tr!("solve.sums.use_the_formula", formula = rule);
        Ok(turn(to, what, tr!("solve.slope.a_rule_to_remember")).map(|turn| Turn { known: true, ..turn }))
    }

    /// Every term of a sum gets a sum of its own.
    fn apart(&self) -> Result<Option<Turn>, Stuck> {
        let mut inside = anew(self.inside);
        if !matches!(inside.kind, Add(_)) {
            // A product of sums, written out.
            let Some(all) = powers(&inside, self.name).filter(|all| all.len() > 1) else {
                let term = Term::of(&inside).ok_or_else(unknown)?;
                let at = term.bases.iter().position(|(base, times)| *times == 1 && matches!(base.kind, Add(_)));
                let Some(at) = at else { return Ok(None) };
                let mut rest = term.clone();
                let (own, _) = rest.bases.remove(at);
                let to = area::times(&own, &rest).ok_or_else(unknown)?;
                return Ok(turn(
                    self.of(to),
                    tr!("solve.simplify.multiply_everything_inside_the_brackets"),
                    tr!("solve.sums.then_it_comes_apart"),
                ));
            };
            inside = sum(&all, self.name, inside.decimal());
            if inside.key() == self.inside.key() || !matches!(inside.kind, Add(_)) {
                return Ok(None);
            }
            return Ok(turn(
                self.of(inside),
                tr!("solve.simplify.multiply_everything_inside_the_brackets"),
                tr!("solve.sums.then_it_comes_apart"),
            ));
        }
        let all = inside.terms().into_iter().map(|term| match term.kind {
            Neg(a) => self.of(*a).minus(),
            _ => self.of(term),
        });
        Ok(turn(
            Node::sum(all.collect()),
            tr!("solve.slope.take_each_term_on_its_own"),
            tr!("solve.sums.the_order_does_not_matter"),
        ))
    }

    /// A sum in which nearly everything cancels, as each term takes away a part of a later one.
    fn telescoping(&self, story: &Story) -> Result<Option<Turn>, Stuck> {
        let name = self.name;
        if let Div(top, low) = &self.inside.kind
            && let (Some(top), Some(low)) = (powers(top, name), powers(low, name))
            && top.len() < low.len()
            && let Some(to) = fractions::apart(&top, &low, name)
        {
            return Ok(turn(self.of(to), tr!("solve.area.split_it_up"), tr!("solve.sums.then_it_comes_apart")));
        }
        let Add(terms) = &self.inside.kind else { return Ok(None) };
        let [a, b] = &terms[..] else { return Ok(None) };
        let (plus, minus) = match (&a.kind, &b.kind) {
            (Neg(a), Neg(_)) if !a.has(name) => return Ok(None),
            (Neg(a), _) => (b.clone(), (**a).clone()),
            (_, Neg(b)) => (a.clone(), (**b).clone()),
            _ => return Ok(None),
        };
        if !plus.has(name) || !minus.has(name) {
            return Ok(None);
        }
        let ahead = |node: &Node, by: i128| {
            self.at(node, &Node::sum(vec![Node::var(name), Node::whole(by)]))
        };
        for by in 1..=4 {
            // `early - late`, where the late one is the early one some terms further on.
            let (early, late, turned) = if same(&ahead(&plus, by), &minus) == Some(true) {
                (&plus, &minus, false)
            } else if same(&ahead(&minus, by), &plus) == Some(true) {
                (&minus, &plus, true)
            } else {
                continue;
            };
            let [low, high] = self.ends;
            let place = |end: &Node, i: i128| {
                simple(&Node::sum(vec![anew(end), Node::whole(i)]), story.style)
            };
            let mut all = Vec::new();
            for i in 0..by {
                all.push(self.at(early, &place(low, i)?));
            }
            if self.is_endless() {
                let gone = series::limit(late, name, high, super::node::Side::Both, &|_| None);
                match gone {
                    Some(0.0) => {}
                    Some(size) if size.is_infinite() => {
                        let to = endless((size < 0.0) == turned);
                        let to = if turned { to } else { to.minus() };
                        return Ok(turn(to, tr!("solve.sums.nearly_all_cancel"), tr!("solve.sums.the_last_one_grows")));
                    }
                    _ => return Ok(None),
                }
            } else {
                for i in 0..by {
                    all.push(self.at(late, &place(high, i + 1 - by)?).minus());
                }
            }
            if turned {
                all = all.into_iter().map(Node::minus).collect();
            }
            let why = if self.is_endless() {
                tr!("solve.sums.the_last_ones_shrink")
            } else {
                tr!("solve.sums.first_and_last_stay")
            };
            return Ok(turn(Node::sum(all), tr!("solve.sums.nearly_all_cancel"), why));
        }
        Ok(None)
    }
}
