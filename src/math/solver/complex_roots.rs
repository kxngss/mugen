//! All the numbers that solve an equation of powers, the ones with an imaginary part too.

use super::complex::{around, joined, sized, standard, work, worked};
use super::equation::{LARGE, answers, both, is, is_equal};
use super::higher::factored;
use super::node::Kind::*;
use super::node::{Node, Q};
use super::simplify::{Stuck, anew, simple};
use super::term::sum;
use super::waves::exact;
use super::{Change, End, Story, Style, UNKNOWN, alone};
use crate::interface::i18n::label;

fn unknown() -> Stuck {
    label(UNKNOWN).into()
}

/// A number with an imaginary part, both of them exact.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Both(Q, Q);

impl Both {
    const ZERO: Self = Self(Q::ZERO, Q::ZERO);

    fn plus(self, other: Self) -> Option<Self> {
        Some(Self(self.0.plus(other.0)?, self.1.plus(other.1)?))
    }

    fn times(self, other: Self) -> Option<Self> {
        let real = self.0.times(other.0)?.plus(self.1.times(other.1)?.minus())?;
        Some(Self(real, self.0.times(other.1)?.plus(self.1.times(other.0)?)?))
    }

    fn minus(self) -> Self {
        Self(self.0.minus(), self.1.minus())
    }

    fn over(self, other: Self) -> Option<Self> {
        let size = other.0.times(other.0)?.plus(other.1.times(other.1)?)?;
        let top = self.times(Self(other.0, other.1.minus()))?;
        Some(Self(top.0.over(size)?, top.1.over(size)?))
    }

    fn node(self) -> Node {
        joined(&Node::number(self.0, false), &Node::number(self.1, false))
    }
}

/// A sum of powers of a letter, the number alone first. What it is multiplied with may have an `i`.
fn powers(node: &Node, name: &str) -> Option<Vec<Both>> {
    let times = |a: &[Both], b: &[Both]| -> Option<Vec<Both>> {
        if a.len() + b.len() > 14 {
            return None;
        }
        let mut all = vec![Both::ZERO; a.len() + b.len() - 1];
        for (i, x) in a.iter().enumerate() {
            for (j, y) in b.iter().enumerate() {
                all[i + j] = all[i + j].plus(x.times(*y)?)?;
            }
        }
        Some(all)
    };
    let one = Both(Q::ONE, Q::ZERO);
    let mut all = match &node.kind {
        Num(q) => vec![Both(*q, Q::ZERO)],
        Var(own) if own == name => vec![Both::ZERO, one],
        Var(own) if own == "i" => vec![Both(Q::ZERO, Q::ONE)],
        Neg(a) => powers(a, name)?.into_iter().map(Both::minus).collect(),
        Add(terms) => {
            let mut sum = vec![Both::ZERO];
            for term in terms {
                let term = powers(term, name)?;
                sum.resize(sum.len().max(term.len()), Both::ZERO);
                for (own, more) in sum.iter_mut().zip(term) {
                    *own = own.plus(more)?;
                }
            }
            sum
        }
        Mul(factors) => factors
            .iter()
            .try_fold(vec![one], |all, factor| times(&all, &powers(factor, name)?))?,
        Div(a, b) | Ratio(a, b) => {
            let [low] = powers(b, name)?[..] else { return None };
            if low == Both::ZERO {
                return None;
            }
            powers(a, name)?.into_iter().map(|q| q.over(low)).collect::<Option<_>>()?
        }
        Pow(a, b) => {
            let count = b.plain().filter(|q| q.is_whole() && (0..=12).contains(&q.top))?;
            let base = powers(a, name)?;
            (0..count.top).try_fold(vec![one], |all, _| times(&all, &base))?
        }
        _ => return None,
    };
    while all.len() > 1 && all.last() == Some(&Both::ZERO) {
        all.pop();
    }
    Some(all)
}

/// Everything on one side of an equation as powers of the letter.
fn all(line: &Node, name: &str) -> Option<Vec<Both>> {
    let (_, left, right) = line.sides()?;
    powers(&Node::sum(vec![left.clone(), right.clone().minus()]), name).filter(|all| all.len() > 1)
}

/// The highest power in an equation.
pub(super) fn degree(line: &Node, name: &str) -> Option<usize> {
    Some(all(line, name)?.len() - 1)
}

/// Whether there are answers that the ordinary way does not find.
pub(super) fn is_wanted(line: &Node, name: &str) -> bool {
    let Some(all) = all(line, name) else { return false };
    if line.has("i") {
        return true;
    }
    let real: Vec<f64> = all.iter().map(|one| one.0.value()).collect();
    match real[..] {
        [_, _] => false,
        [c, b, a] => b * b - 4.0 * a * c < 0.0,
        // From the third power on it is quicker to offer it than to know.
        _ => real[1..].iter().any(|q| *q != 0.0) && real[0] != 0.0 || real[1..real.len() - 1].iter().any(|q| *q != 0.0),
    }
}

/// `x = …` with the right side worked out step by step.
fn finished(story: &mut Story, left: &str, value: &Node) -> Result<Node, Stuck> {
    let mut own = Story::new(value, story.style);
    work(&mut own)?;
    for change in own.all {
        story.push(Change { after: is(left, change.after), ..change });
    }
    Ok(own.now)
}

pub(super) fn roots(story: &mut Story, name: &str) -> Result<End, Stuck> {
    let style = story.style;
    let all = all(&story.now, name).ok_or_else(unknown)?;
    let real: Option<Vec<Q>> = all.iter().map(|one| (one.1 == Q::ZERO).then_some(one.0)).collect();
    if let [b, a] = all[..] {
        let value = Node::over(b.minus().node(), a.node());
        story.add(
            is(name, value.clone()),
            Vec::new(),
            tr!("solve.complex.get_the_letter_alone"),
            tr!("solve.complex.i_counts_like_a_number"),
        );
        finished(story, name, &value)?;
        return Ok(End::Done(None));
    }
    let mut values = Vec::new();
    // Only one power of the letter.
    if all[1..all.len() - 1].iter().all(|one| *one == Both::ZERO) && (all.len() > 4 || real.is_none()) {
        let far = all[0].minus().over(all[all.len() - 1]).ok_or(label(LARGE))?;
        let times = all.len() - 1;
        let near = Node::power(Node::var(name), Node::whole(times as i128));
        story.add(
            is_equal(near.clone(), far.node()),
            Vec::new(),
            tr!("solve.complex.get_the_letter_alone"),
            tr!("solve.complex.i_counts_like_a_number"),
        );
        if times > 2 {
            return circle(story, name, &near, far);
        }
        let root = under(far).ok_or_else(unknown)?;
        split(story, name, None, far, &root)?;
        return Ok(End::Done(None));
    }
    let Some(real) = real else {
        let [c, b, a] = all[..] else { return Err(unknown()) };
        // The formula for all quadratic equations, whatever numbers are in it.
        let two = Both(Q::whole(2), Q::ZERO);
        let middle = (b.minus().over(a.times(two).ok_or(label(LARGE))?)).ok_or(label(LARGE))?;
        let far = middle.times(middle).and_then(|square| square.plus(c.over(a)?.minus()));
        let far = far.ok_or(label(LARGE))?;
        let near = Node::sum([vec![Node::var(name)], middle.minus().node().terms()].concat());
        story.add(
            is_equal(Node::power(near, Node::whole(2)), far.node()),
            Vec::new(),
            tr!("solve.area.complete_the_square"),
            tr!("solve.complex.i_counts_like_a_number"),
        );
        let root = under(far).ok_or_else(unknown)?;
        split(story, name, Some(middle), far, &root)?;
        return Ok(End::Done(None));
    };
    let (_, factors) = factored(&sum(&real, name, false), name).ok_or(label(LARGE))?;
    let factors: Vec<Vec<Q>> = factors.iter().flat_map(|(factor, _)| halved(factor, name)).collect();
    if let [one] = &factors[..]
        && one.len() == 3
        && real.len() == 3
    {
        quadratic(story, name, one, true)?;
        return Ok(End::Done(None));
    }
    if factors.iter().any(|factor| factor.len() > 3) {
        return Err(unknown());
    }
    let (_, all) = factored(&sum(&real, name, false), name).ok_or(label(LARGE))?;
    let product = all.iter().flat_map(|(factor, times)| {
        halved(factor, name).into_iter().map(|own| {
            let own = sum(&own, name, false);
            if *times == 1 { own } else { Node::power(own, Node::whole((*times).into())) }
        })
    });
    story.add(
        is_equal(Node::product(product.collect()), Node::whole(0)),
        Vec::new(),
        tr!("solve.complex.write_it_as_a_product"),
        tr!("solve.higher.a_product_is_0"),
    );
    for factor in &factors {
        if let [c, b] = factor[..] {
            values.push(Node::number(c.minus().over(b).ok_or(label(LARGE))?, false));
            continue;
        }
        story.add(
            is_equal(sum(factor, name, false), Node::whole(0)),
            Vec::new(),
            tr!("solve.complex.take_the_factor", factor = story.tex(&sum(factor, name, false))),
            tr!("solve.higher.each_can_be_solved_alone"),
        );
        values.extend(quadratic(story, name, factor, false)?);
    }
    story.add(
        answers(name, values, style),
        Vec::new(),
        tr!("solve.complex.collect_all_answers"),
        tr!("solve.complex.as_many_as_the_power"),
    );
    Ok(End::Done(None))
}

/// A factor with only every second power comes apart once more, if its squares have plain values.
fn halved(factor: &Node, name: &str) -> Vec<Vec<Q>> {
    let own = super::term::powers(factor, name).unwrap_or_default();
    let even = own.len() == 5 && own[1] == Q::ZERO && own[3] == Q::ZERO;
    if even {
        let half = sum(&[own[0], own[2], own[4]], name, false);
        if let Some((_, parts)) = factored(&half, name) {
            let parts: Option<Vec<Vec<Q>>> = parts
                .iter()
                .map(|(part, times)| {
                    let all = super::term::powers(part, name)?;
                    (all.len() == 2 && *times == 1).then(|| vec![all[0], Q::ZERO, all[1]])
                })
                .collect();
            if let Some(parts) = parts {
                return parts;
            }
        }
    }
    vec![own]
}

/// The root of a number as `a+bi`, if both parts can be written with roots of fractions.
fn under(far: Both) -> Option<Node> {
    let root = |q: Q| {
        let node = Node::new(Root(Box::new(Node::number(q, false)), 2));
        simple(&node, Style::American).ok()
    };
    let Both(p, q) = far;
    if q == Q::ZERO {
        let size = root(Q { top: p.top.abs(), low: p.low })?;
        return Some(if p.top < 0 { joined(&Node::whole(0), &size) } else { size });
    }
    let size = p.times(p)?.plus(q.times(q)?)?.root(2)?;
    let half = |sum: Q| root(sum.over(Q::whole(2))?);
    let (a, b) = (half(size.plus(p)?)?, half(size.plus(p.minus())?)?);
    Some(joined(&a, &if q.top < 0 { b.minus() } else { b }))
}

/// `x = m ± √far`, and what that is.
fn split(story: &mut Story, name: &str, middle: Option<Both>, far: Both, root: &Node) -> Result<(), Stuck> {
    let style = story.style;
    let side = |root: Node| {
        let middle = middle.filter(|middle| *middle != Both::ZERO).map(|own| Box::new(own.node()));
        let root = Node::new(PlusMinus(middle, Box::new(root)));
        is(&both(name, style), root)
    };
    story.add(
        side(Node::new(Root(Box::new(far.node()), 2))),
        Vec::new(),
        tr!("solve.equation.take_the_root"),
        tr!("solve.equation.the_pm_means_once_with_plus_once"),
    );
    let what = tr!("solve.complex.the_root_is", term = story.tex(&far.node()), root = story.tex(root));
    let why = if far.1 == Q::ZERO {
        tr!("solve.complex.i_is_the_root")
    } else {
        tr!("solve.complex.compare_the_parts_of_the_square")
    };
    story.add(side(root.clone()), Vec::new(), what, why);
    let middle = middle.unwrap_or(Both::ZERO).node();
    let mut values = Vec::new();
    for root in [root.clone(), root.clone().minus()] {
        values.push(worked(&Node::sum(vec![anew(&middle), anew(&root)]), style)?);
    }
    story.add(
        answers(name, values, style),
        Vec::new(),
        tr!("solve.equation.once_with_plus_once_with_minus"),
        tr!("solve.complex.as_many_as_the_power"),
    );
    Ok(())
}

/// Both answers of a quadratic equation without an `i` in it. If it is `last`, they are the answer.
fn quadratic(story: &mut Story, name: &str, all: &[Q], last: bool) -> Result<Vec<Node>, Stuck> {
    let style = story.style;
    let [c, b, a] = all[..] else { return Err(unknown()) };
    let many = both(name, style);
    let square = |q: Q| q.times(q);
    let d = square(b).and_then(|own| own.plus(a.times(c)?.times(Q::whole(-4))?)).ok_or(label(LARGE))?;
    let low = a.times(Q::whole(2)).ok_or(label(LARGE))?;
    let rooted = Node::new(Root(Box::new(Node::number(d, false)), 2));
    if b == Q::ZERO {
        let far = c.minus().over(a).ok_or(label(LARGE))?;
        story.add(
            is_equal(Node::power(Node::var(name), Node::whole(2)), Node::number(far, false)),
            Vec::new(),
            tr!("solve.complex.get_the_letter_alone"),
            tr!("solve.complex.i_counts_like_a_number"),
        );
        let far = Both(far, Q::ZERO);
        let root = under(far).ok_or_else(unknown)?;
        split(story, name, None, far, &root)?;
        return super::check::found(&story.now).ok_or_else(unknown);
    }
    let line = |root: &Node, low: &Node| {
        let top = PlusMinus(Some(Box::new(Node::number(b.minus(), false))), Box::new(anew(root)));
        is(&many, if low.plain() == Some(Q::ONE) { Node::new(top) } else { Node::over(Node::new(top), anew(low)) })
    };
    if style == Style::European {
        story.add(
            is(r"\Delta", Node::number(d, false)),
            Vec::new(),
            tr!("solve.equation.compute_the_discriminant_delta_b_2_4ac"),
            tr!("solve.complex.the_discriminant_says_it"),
        );
    }
    let low = Node::number(low, false);
    let known = tr!("solve.equation.here_a_a_b_b_and_c", a = a.top, b = b.top, c = c.top);
    story.add(
        line(&rooted, &low),
        Vec::new(),
        tr!("solve.equation.put_the_numbers_into_the_quadratic_formula"),
        tr!("solve.equation.known_the_formula_name_frac_b_pm", known = known, name = name),
    );
    let root = under(Both(d, Q::ZERO)).ok_or_else(unknown)?;
    if d.top < 0 {
        let what = tr!("solve.complex.the_root_is", term = story.tex(&Node::number(d, false)), root = story.tex(&root));
        story.add(line(&root, &low), Vec::new(), what, tr!("solve.complex.i_is_the_root"));
    }
    let mut values = Vec::new();
    for root in [anew(&root), anew(&root).minus()] {
        let top = Node::sum(vec![Node::number(b.minus(), false), root]);
        values.push(worked(&Node::over(top, anew(&low)), style)?);
    }
    if last {
        story.add(
            answers(name, values.clone(), style),
            Vec::new(),
            tr!("solve.equation.once_with_plus_once_with_minus"),
            tr!("solve.complex.as_many_as_the_power"),
        );
    }
    Ok(values)
}

/// The numbers whose power is another one: they stand on a circle, all as far from each other.
fn circle(story: &mut Story, name: &str, near: &Node, far: Both) -> Result<End, Stuck> {
    let style = story.style;
    let Pow(_, times) = &near.kind else { return Err(unknown()) };
    let times = times.plain().ok_or_else(unknown)?.top;
    let parts = standard(&far.node(), style).ok_or_else(unknown)?;
    let [size, angle] = sized(&parts, style)?;
    let whole = |node: Node| match size.plain() {
        Some(Q::ONE) => node,
        _ => Node::product(vec![anew(&size), node]),
    };
    story.add(
        is_equal(near.clone(), whole(around(&angle))),
        Vec::new(),
        tr!("solve.complex.write_it_with_an_angle"),
        tr!("solve.complex.eulers_formula"),
    );
    let index = u32::try_from(times).map_err(|_| unknown())?;
    let length = simple(&Node::new(Root(Box::new(size), index)), style)?;
    let pi = || Node::new(Fixed(r"\pi", std::f64::consts::PI));
    let mut long = Vec::new();
    let mut values = Vec::new();
    for k in 0..times {
        let turned = Node::product(vec![Node::whole(2 * k), pi()]);
        let own = Node::over(Node::sum(vec![anew(&angle), turned]), Node::whole(times));
        let own = simple(&own, style)?;
        let sized = |node: Node| match length.plain() {
            Some(Q::ONE) => node,
            _ => Node::product(vec![anew(&length), node]),
        };
        let polar = if own.is_zero() { anew(&length) } else { sized(around(&own)) };
        long.push(anew(&polar));
        // Angles without exact values stay the way they are.
        values.push(match exact("cos", &own).zip(exact("sin", &own)) {
            Some((cos, sin)) => {
                let part = |wave: Node| simple(&sized(wave), style);
                joined(&part(cos)?, &part(sin)?)
            }
            None => polar,
        });
    }
    story.add(
        answers(name, long, style),
        Vec::new(),
        tr!("solve.complex.divide_the_angle", times = times),
        tr!("solve.complex.a_full_turn_more"),
    );
    story.add(
        answers(name, values, style),
        Vec::new(),
        tr!("solve.complex.work_out_the_angles"),
        tr!("solve.complex.eulers_formula"),
    );
    Ok(End::Done(None))
}

/// Whether a line says what a letter is already.
pub(super) fn is_answer(line: &Node, name: &str) -> bool {
    line.sides().is_some_and(|(_, left, right)| alone(left, name) && standard(right, Style::American).is_some())
}
