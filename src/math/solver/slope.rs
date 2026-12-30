//! Derivatives, one rule at a time.

use super::exponents::logarithm;
use super::node::{Id, Kind::*, Node, Q};
use super::simplify::{Stuck, anew};
use super::term::Term;
use super::{End, Group, Story, Style, UNKNOWN, group};

pub fn differentiate(story: &mut Story, name: &str) -> Result<End, Stuck> {
    if let Some((sign, left, right)) = story.now.sides() {
        let Var(own) = &left.kind else {
            return Err(crate::interface::i18n::label(UNKNOWN).into());
        };
        // `f(x)` has its mark on the name in both notations.
        let prime = match (own.split_once('('), story.style) {
            (Some((f, rest)), _) => format!("{f}'({rest}"),
            (None, Style::European) => format!("{own}'"),
            (None, Style::American) => format!(r"\frac{{d{own}}}{{d{name}}}"),
        };
        let left = Node::var(prime);
        let from = story.now.sides().map(|(_, left, _)| left.id);
        let slope = Node::new(Slope(Box::new(right.clone()), name.into(), false));
        let groups = vec![group(from, [left.id])];
        story.add(
            Node::rel(sign, left, slope),
            groups,
            tr!("solve.slope.take_the_derivative"),
            tr!("solve.slope.the_derivative_tells_how_fast_the_value"),
        );
    }
    let mut orders = deep(&story.now);
    for _ in 0..80 {
        let count = deep(&story.now);
        if count == 0 {
            story.simplify()?;
            return Ok(End::Done(None));
        }
        // The next derivative is far shorter of something that is tidy.
        if count < orders {
            orders = count;
            story.simplify()?;
        }
        step(story)?;
    }
    Err(crate::interface::i18n::label(UNKNOWN).into())
}

/// The letter of the derivatives in a term, if they are all there is to work out in it.
pub(super) fn only(node: &Node) -> Option<String> {
    fn gather(node: &Node, all: &mut Vec<Option<String>>) {
        match &node.kind {
            // Partial derivatives may be by several letters, one after the other.
            Slope(_, name, false) => all.push(Some(name.clone())),
            Slope(_, name, true) => all.push(Some(format!(r"\partial {name}"))),
            Area(..) | Sum(..) | Limit(..) | Reach(..) => all.push(None),
            _ => {}
        }
        node.parts().into_iter().for_each(|part| gather(part, all));
    }
    let mut all = Vec::new();
    gather(node, &mut all);
    let first = all.first()?.clone();
    let partial = |own: &Option<String>| own.as_ref()?.strip_prefix(r"\partial ").map(str::to_owned);
    if let Some(name) = partial(&first) {
        return all.iter().all(|own| partial(own).is_some()).then_some(name);
    }
    all.iter().all(|own| *own == first).then_some(first)?
}

/// How many derivatives are inside each other.
fn deep(node: &Node) -> usize {
    let inside = node.parts().into_iter().map(deep).max().unwrap_or(0);
    inside + usize::from(matches!(node.kind, Slope(..)))
}

/// The derivatives in a line that have no other one inside.
fn slopes(node: &Node) -> Vec<Node> {
    match &node.kind {
        Slope(inside, ..) if deep(inside) == 0 => vec![node.clone()],
        _ => node.parts().into_iter().flat_map(slopes).collect(),
    }
}

/// The derivative of a number times a power of the letter.
fn single(node: &Node, name: &str) -> Option<Node> {
    let term = Term::of(node)?;
    let times = term.degree(name)?;
    if times == 0 {
        return Some(Node::whole(0));
    }
    let count = Q::whole(times.into());
    let mut next = term.with(term.count.times(count)?);
    for (base, own) in &mut next.bases {
        if matches!(&base.kind, Var(letter) if letter == name) {
            *own -= 1;
        }
    }
    next.bases.retain(|(_, times)| *times != 0);
    Some(next.node())
}

/// The derivative of a function by what is inside it, and that.
fn known(node: &Node, name: &str) -> Option<(Node, Node)> {
    let e = Node::new(Fixed("e", std::f64::consts::E));
    let ln = |of: &Node| logarithm(&e, anew(of));
    let below = |low: Node| Node::over(Node::whole(1), low);
    let square = |of: Node| Node::power(of, Node::whole(2));
    let (inside, to) = match &node.kind {
        Pow(base, times) if !base.has(name) => {
            let own = anew(node);
            let to = match &base.kind {
                Fixed("e", _) => own,
                _ => Node::product(vec![own, ln(base)]),
            };
            (times, to)
        }
        Log(base, u) if !base.has(name) => {
            (u, below(Node::product(vec![anew(u), ln(base)])))
        }
        Call(function, u) => {
            let call = |name: &'static str| Node::new(Call(name, Box::new(anew(u))));
            let one = |minus: bool| {
                let own = square(anew(u));
                Node::sum(vec![Node::whole(1), if minus { own.minus() } else { own }])
            };
            let root = || Node::new(Root(Box::new(one(true)), 2));
            let to = match *function {
                "sin" => call("cos"),
                "cos" => call("sin").minus(),
                "tan" => below(square(call("cos"))),
                "cot" => below(square(call("sin"))).minus(),
                "sinh" => call("cosh"),
                "cosh" => call("sinh"),
                "tanh" => below(square(call("cosh"))),
                "arcsin" => below(root()),
                "arccos" => below(root()).minus(),
                "arctan" => below(one(false)),
                "arccot" => below(one(false)).minus(),
                "ln" => below(anew(u)),
                "log" => below(Node::product(vec![anew(u), ln(&Node::whole(10))])),
                _ => return None,
            };
            (u, to)
        }
        _ => return None,
    };
    Some(((**inside).clone(), to))
}

fn step(story: &mut Story) -> Result<(), Stuck> {
    let all = slopes(&story.now);
    let mut next = story.now.clone();
    let mut groups: Vec<Group> = Vec::new();
    // Sums come apart first, all of them at once.
    for slope in &all {
        let Slope(inside, name, partial) = &slope.kind else {
            continue;
        };
        let Add(terms) = &inside.kind else { continue };
        let of = |node: Node, name: &str| Node::new(Slope(Box::new(node), name.into(), *partial));
        let apart = terms.iter().map(|term| match &term.kind {
            Neg(a) => of((**a).clone(), name).minus(),
            _ => of(term.clone(), name),
        });
        next = next.swapped(slope.id, &Node::sum(apart.collect()), true);
    }
    if next.key() != story.now.key() {
        story.add(
            next,
            groups,
            tr!("solve.slope.take_each_term_on_its_own"),
            tr!("solve.slope.the_change_of_a_sum_is_the"),
        );
        return Ok(());
    }
    let mut powers = false;
    for slope in &all {
        let Slope(inside, name, _) = &slope.kind else {
            continue;
        };
        if let Some(done) = single(inside, name) {
            powers |= inside.has(name);
            let ids: Vec<Id> = if done.is_zero() {
                Vec::new()
            } else {
                vec![done.id]
            };
            groups.push(group([slope.id], ids));
            next = next.swapped(slope.id, &done, false);
        }
    }
    if !groups.is_empty() {
        let (what, why) = if powers {
            (
                tr!("solve.slope.the_power_comes_down_in_front_then"),
                tr!("solve.slope.picture_a_square_with_side_x_grow"),
            )
        } else {
            (
                tr!("solve.slope.what_never_changes_has_the_derivative_0"),
                tr!("solve.slope.the_derivative_tells_how_fast_the_value_2"),
            )
        };
        story.add(next, groups, what, why);
        return Ok(());
    }
    let slope = &all[0];
    let Slope(inside, name, partial) = &slope.kind else {
        return Err(crate::interface::i18n::label(UNKNOWN).into());
    };
    let of = |node: Node, name: &str| Node::new(Slope(Box::new(node), name.into(), *partial));
    let still = |node: &Node| !node.has(name);
    let (to, what, why) = match &inside.kind {
        Neg(a) => (
            of((**a).clone(), name).minus(),
            tr!("solve.slope.the_minus_stays_in_front"),
            tr!("solve.slope.the_opposite_of_something_changes_just_as"),
        ),
        Mul(factors) if factors.iter().any(still) => {
            let (fixed, moving): (Vec<Node>, Vec<Node>) = factors.iter().cloned().partition(still);
            let mut all = fixed;
            all.push(of(Node::product(moving), name));
            (
                Node::product(all),
                tr!("solve.slope.the_factor_stays_in_front"),
                tr!("solve.slope.three_times_as_much_changes_three_times"),
            )
        }
        Mul(factors) => {
            let u = factors[0].clone();
            let v = Node::product(factors[1..].to_vec());
            let to = Node::sum(vec![
                Node::product(vec![of(u.clone(), name), v.clone()]),
                Node::product(vec![anew(&u), of(anew(&v), name)]),
            ]);
            (
                to,
                tr!("solve.slope.use_the_product_rule"),
                tr!("solve.slope.both_factors_change_so_change_of_the"),
            )
        }
        Div(u, v) | Ratio(u, v) if still(v) => (
            Node::over(of((**u).clone(), name), (**v).clone()),
            tr!("solve.slope.the_bottom_number_stays_where_it_is"),
            tr!("solve.slope.half_as_much_changes_half_as_fast"),
        ),
        Div(u, v) | Ratio(u, v) => {
            let top = Node::sum(vec![
                Node::product(vec![of((**u).clone(), name), (**v).clone()]),
                Node::product(vec![anew(u), of(anew(v), name)]).minus(),
            ]);
            (
                Node::over(top, Node::power(anew(v), Node::whole(2))),
                tr!("solve.slope.use_the_quotient_rule"),
                tr!("solve.slope.a_growing_top_makes_the_fraction_bigger"),
            )
        }
        Pow(u, times) if times.plain().is_some() => {
            let count = times.plain().unwrap_or(Q::ONE);
            let less = count.plus(Q::ONE.minus()).ok_or(crate::interface::i18n::label(UNKNOWN))?;
            let less = Node::number(less, times.decimal());
            let outer = if count == Q::whole(2) {
                (**u).clone()
            } else {
                Node::power((**u).clone(), less)
            };
            let factors = vec![(**times).clone(), outer, of(anew(u), name)];
            (
                Node::product(factors),
                tr!("solve.slope.use_the_chain_rule"),
                tr!("solve.slope.one_function_sits_inside_another_like_gears"),
            )
        }
        Root(u, 2) => {
            let low = Node::product(vec![Node::whole(2), (**inside).clone()]);
            (
                Node::over(of(anew(u), name), low),
                tr!("solve.slope.use_the_chain_rule_for_a_root"),
                tr!("solve.slope.the_root_of_x_changes_by_frac"),
            )
        }
        _ if let Some((u, outer)) = known(inside, name) => {
            if matches!(u.kind, Var(_)) {
                let what = tr!(
                    "solve.slope.the_derivative_of",
                    term = story.tex(inside),
                    slope = story.tex(&outer)
                );
                let after = story.now.swapped(slope.id, &outer, true);
                story.add(after, Vec::new(), what, tr!("solve.slope.a_rule_to_remember"));
                return Ok(());
            }
            let (outer, minus) = match outer.kind {
                Neg(inner) => (*inner, true),
                _ => (outer, false),
            };
            let mut factors = match outer.kind {
                Mul(all) => all,
                _ => vec![outer],
            };
            factors.push(of(u, name));
            let to = Node::product(factors);
            (
                if minus { to.minus() } else { to },
                tr!("solve.slope.use_the_chain_rule"),
                tr!("solve.slope.one_function_sits_inside_another_like_gears"),
            )
        }
        _ => return Err(crate::interface::i18n::label(UNKNOWN).into()),
    };
    let after = story.now.swapped(slope.id, &to, true);
    story.add(after, Vec::new(), what, why);
    Ok(())
}
