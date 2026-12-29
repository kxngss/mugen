//! Quadratic equations: by splitting, by completing the square and by the formula.

use super::check::close;
use super::equation::{LARGE, SQUARE, Unknown, alone, answers, both, free, is, whole};
use super::node::Kind::*;
use super::node::{Joint, Node, Q, Sign, gcd, lcm};
use super::simplify::{Stuck, anew, simple};
use super::term::{Term, powers, sum};
use super::write::{decimal, tex};
use super::{End, Story, Style, UNKNOWN};

pub(super) fn quadratic(story: &mut Story, name: &str, all: [Q; 3]) -> Result<End, Stuck> {
    let style = story.style;
    let line = story.now.clone();
    let (_, left, right) = line.sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
    // A square with nothing else that has the letter in it.
    for (home, near, far) in [(0, left, right), (1, right, left)] {
        let base = Term::of(near).and_then(|term| {
            let mut own = term.bases.iter().filter(|(base, _)| base.has(name));
            let one = own.next().filter(|(_, times)| *times == 2)?.0.clone();
            let line = powers(&one, name).is_some_and(|all| all.len() == 2);
            (own.next().is_none() && line).then_some(one)
        });
        if let Some(base) = base.filter(|_| !far.has(name)) {
            let far = simple(far, style)?;
            if far.plain().is_some() {
                return squared(story, name, base, home);
            }
        }
    }
    // A product that is nothing.
    for (near, far) in [(left, right), (right, left)] {
        if let (Mul(factors), true) = (&near.kind, far.is_zero()) {
            let own: Vec<Node> = factors.iter().filter(|f| f.has(name)).cloned().collect();
            let lines = own
                .iter()
                .all(|f| powers(f, name).is_some_and(|all| all.len() == 2));
            if let ([a, b], true) = (&own[..], lines) {
                let (a, b) = (a.clone(), b.clone());
                return split(story, name, [a, b]);
            }
        }
    }
    if all[1] == Q::ZERO {
        let unknown = Unknown {
            node: Node::power(Node::var(name), whole(2)),
            name: name.into(),
            times: 2,
        };
        return match free(story, &unknown)? {
            End::Done(_) => squared(story, name, Node::var(name), 0),
            other => Ok(other),
        };
    }
    // Whole numbers, and the first one above zero.
    let scale = all.iter().fold(1, |by, q| lcm(by, q.low));
    if scale > 1_000_000 {
        return Err(crate::interface::i18n::label(LARGE).into());
    }
    let scale = if all[0].top < 0 { -scale } else { scale };
    let [a, b, c] = all.map(|q| q.top * (scale / q.low));
    if [a, b, c].iter().any(|n| n.abs() > 1_000_000) {
        return Err(crate::interface::i18n::label(LARGE).into());
    }
    let tidy = Node::rel(
        Sign::Equal,
        sum(&[Q::whole(c), Q::whole(b), Q::whole(a)], name, false),
        whole(0),
    );
    story.add(
        tidy,
        Vec::new(),
        tr!("solve.equation.tidy_up_so_one_side_is_0"),
        tr!(
            "solve.equation.every_quadratic_can_be_written_as_a",
            name = name
        ),
    );
    if c == 0 {
        let rest = sum(&[Q::whole(b), Q::whole(a)], name, false);
        let own = Node::var(name);
        let after = Node::rel(
            Sign::Equal,
            Node::product(vec![own.clone(), rest.clone()]),
            whole(0),
        );
        story.add(
            after,
            Vec::new(),
            tr!("solve.equation.pull_out_the_name", name = name),
            tr!(
                "solve.equation.both_terms_contain_name_so_we_write",
                name = name
            ),
        );
        return split(story, name, [own, rest]);
    }
    formula(story, name, [a, b, c])
}

/// Two factors that make nothing together: one of them has to be nothing.
fn split(story: &mut Story, name: &str, factors: [Node; 2]) -> Result<End, Stuck> {
    let style = story.style;
    let joint = match style {
        Style::European => Joint::Items,
        Style::American => Joint::Or,
    };
    let lines = factors
        .each_ref()
        .map(|one| Node::rel(Sign::Equal, one.clone(), whole(0)));
    let mut roots = Vec::new();
    for factor in &factors {
        let line = powers(factor, name).ok_or(crate::interface::i18n::label(UNKNOWN))?;
        roots.push(
            line[0]
                .minus()
                .over(line[1])
                .ok_or(crate::interface::i18n::label(LARGE))?,
        );
    }
    let decimal = story.now.decimal();
    story.add(
        Node::new(List(joint, lines.into())),
        Vec::new(),
        tr!("solve.equation.set_each_factor_to_zero"),
        tr!("solve.equation.if_two_things_multiply_to_0_at"),
    );
    finish(story, name, [roots[0], roots[1]], decimal);
    Ok(End::Done(None))
}

/// Writes down both answers of two small equations, or the one if they are the same.
fn finish(story: &mut Story, name: &str, roots: [Q; 2], decimal: bool) {
    let after = if roots[0] == roots[1] {
        is(name, Node::number(roots[0], decimal))
    } else {
        let values = roots.map(|root| Node::number(root, decimal));
        answers(name, values, story.style)
    };
    story.add(
        after,
        Vec::new(),
        tr!("solve.equation.solve_the_two_small_equations"),
        tr!("solve.equation.each_of_them_has_the_letter_only"),
    );
}

/// Undoes a square: `(x-1)² = 4`.
fn squared(story: &mut Story, name: &str, base: Node, home: usize) -> Result<End, Stuck> {
    let style = story.style;
    let unknown = Unknown {
        node: Node::power(base.clone(), whole(2)),
        name: name.into(),
        times: 2,
    };
    // The square is only ever divided by something here, and stays in its brackets.
    story.work_out_side(1 - home)?;
    alone(story, &unknown, home)?;
    let (_, left, right) = story.now.sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
    let far = if home == 0 { right } else { left }.clone();
    let value = far.plain().ok_or(crate::interface::i18n::label(UNKNOWN))?;
    let line = powers(&base, name).ok_or(crate::interface::i18n::label(UNKNOWN))?;
    let root = Node::new(Root(Box::new(far.clone()), 2));
    if value == Q::ZERO {
        let after = Node::rel(Sign::Equal, base.clone(), whole(0));
        story.add(
            after,
            Vec::new(),
            tr!("solve.equation.take_the_square_root_of_both_sides"),
            tr!("solve.equation.only_0_times_itself_makes_0_so"),
        );
        let unknown = Unknown {
            node: Node::var(name),
            name: name.into(),
            times: 1,
        };
        return free(story, &unknown);
    }
    let single = matches!(base.kind, Var(_));
    let own = if single {
        Node::var(both(name, style))
    } else {
        base.clone()
    };
    let sides = Node::new(PlusMinus(None, Box::new(root)));
    story.add(
        Node::rel(Sign::Equal, own.clone(), sides),
        Vec::new(),
        tr!("solve.equation.take_the_square_root_of_both_sides"),
        if value.top < 0 {
            tr!("solve.equation.the_root_undoes_the_square_but_look")
        } else {
            tr!("solve.equation.the_root_undoes_the_square_we_write")
        },
    );
    if value.top < 0 {
        return Ok(End::Never(crate::interface::i18n::label(SQUARE).into()));
    }
    let Some(clean) = value.root(2) else {
        story.simplify()?;
        if !single {
            // What stands next to the letter goes over, to both answers.
            let (_, _, right) = story.now.sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
            let PlusMinus(_, size) = &right.kind else {
                return Err(crate::interface::i18n::label(UNKNOWN).into());
            };
            let (shift, by) = (line[0].minus(), line[1]);
            let size = (**size).clone();
            let front = (shift != Q::ZERO).then(|| Box::new(Node::number(shift, far.decimal())));
            let top = Node::new(PlusMinus(front, Box::new(size)));
            let many = both(name, style);
            let after = if by == Q::ONE {
                is(&many, top)
            } else {
                is(&many, Node::over(top, Node::number(by, far.decimal())))
            };
            let what = tr!("solve.equation.get_the_name_alone", name = name);
            let why = tr!("solve.equation.what_is_next_to_the_letter_goes");
            story.add(after, Vec::new(), what, why);
        }
        return Ok(End::Done(None));
    };
    let decimal = far.decimal();
    let size = Node::number(clean, decimal);
    story.add(
        Node::rel(Sign::Equal, own, Node::new(PlusMinus(None, Box::new(size)))),
        Vec::new(),
        tr!("solve.equation.take_the_root"),
        tr!("solve.equation.the_root_asks_which_number_multiplied_by"),
    );
    let values = [clean, clean.minus()];
    let words = (
        tr!("solve.equation.split_pm_into_two_answers"),
        tr!("solve.equation.the_pm_means_once_with_plus_once"),
    );
    if single {
        let after = answers(name, values.map(|q| Node::number(q, decimal)), style);
        story.add(after, Vec::new(), words.0, words.1);
        return Ok(End::Done(None));
    }
    let joint = match style {
        Style::European => Joint::Items,
        Style::American => Joint::Or,
    };
    let lines = values.map(|q| Node::rel(Sign::Equal, anew(&base), Node::number(q, decimal)));
    story.add(
        Node::new(List(joint, lines.into())),
        Vec::new(),
        words.0,
        words.1,
    );
    let mut roots = [Q::ZERO; 2];
    for (root, value) in roots.iter_mut().zip(values) {
        let rest = value
            .plus(line[0].minus())
            .ok_or(crate::interface::i18n::label(LARGE))?;
        *root = rest.over(line[1]).ok_or(crate::interface::i18n::label(LARGE))?;
    }
    finish(story, name, roots, decimal);
    Ok(End::Done(None))
}

/// The formula for every quadratic. In Europe what is under its root comes first.
fn formula(story: &mut Story, name: &str, [a, b, c]: [i128; 3]) -> Result<End, Stuck> {
    let european = story.style == Style::European;
    let style = story.style;
    let d = b * b - 4 * a * c;
    let many = both(name, style);
    // `-(-5)` is what the formula says, before anybody works it out.
    let minus = |n: i128| Node::new(Neg(Box::new(whole(n))));
    let under = || {
        Node::sum(vec![
            Node::power(whole(b), whole(2)),
            Node::new(Neg(Box::new(Node::product(vec![
                whole(4),
                whole(a),
                whole(c),
            ])))),
        ])
    };
    let rooted = |inside: Node| Node::new(Root(Box::new(inside), 2));
    let line = |top: Node, low: Node| is(&many, Node::over(top, low));
    let mixed = |a: Node, b: Node| Node::new(PlusMinus(Some(Box::new(a)), Box::new(b)));
    let twice = || Node::product(vec![whole(2), whole(a)]);
    let known = tr!("solve.equation.here_a_a_b_b_and_c", a = a, b = b, c = c);
    if european {
        story.add(
            is(r"\Delta", under()),
            Vec::new(),
            tr!("solve.equation.compute_the_discriminant_delta_b_2_4ac"),
            tr!(
                "solve.equation.known_the_discriminant_tells_how_many_answers",
                known = known
            ),
        );
        let (what, why) = match d.signum() {
            1 => (
                tr!("solve.equation.delta_0_two_answers"),
                tr!("solve.equation.a_positive_number_has_two_roots_one"),
            ),
            0 => (
                tr!("solve.equation.delta_0_one_answer"),
                tr!("solve.equation.the_root_of_0_is_0_so"),
            ),
            _ => (
                tr!("solve.equation.delta_0_no_real_answer"),
                tr!("solve.equation.we_would_need_the_root_of_a"),
            ),
        };
        story.add(is(r"\Delta", whole(d)), Vec::new(), what, why);
        if d < 0 {
            return Ok(End::Never(tr!(
                "solve.equation.no_real_solution_because_delta_d_is",
                d = d
            )));
        }
    } else {
        story.add(
            line(mixed(minus(b), rooted(under())), twice()),
            Vec::new(),
            tr!("solve.equation.put_the_numbers_into_the_quadratic_formula"),
            tr!(
                "solve.equation.known_the_formula_name_frac_b_pm",
                known = known,
                name = name
            ),
        );
        story.add(
            line(mixed(whole(-b), rooted(whole(d))), whole(2 * a)),
            Vec::new(),
            tr!("solve.equation.work_out_what_is_under_the_root"),
            tr!(
                "solve.equation.term_d_and_the_bottom_is_other",
                term = tex(&under(), style),
                d = d,
                other = tex(&twice(), style),
                first = 2 * a
            ),
        );
        if d < 0 {
            return Ok(End::Never(tr!(
                "solve.equation.no_real_solution_because_the_number_under",
                d = d
            )));
        }
    }
    let answer = |top: i128| Q::new(top, 2 * a).map(|q| Node::number(q, false));
    if d == 0 {
        if european {
            story.add(
                is(name, Node::over(minus(b), twice())),
                Vec::new(),
                tr!(
                    "solve.equation.put_the_numbers_into_name_frac_b",
                    name = name
                ),
                tr!("solve.equation.with_delta_0_the_root_disappears_from"),
            );
        }
        let after = is(name, answer(-b).ok_or(crate::interface::i18n::label(LARGE))?);
        let why = if european {
            tr!("solve.equation.what_is_left_is_plain_arithmetic")
        } else {
            tr!("solve.equation.the_root_of_0_is_0_so_2")
        };
        story.add(after, Vec::new(), tr!("solve.equation.work_it_out"), why);
        return Ok(End::Done(None));
    }
    if european {
        story.add(
            line(mixed(minus(b), rooted(whole(d))), twice()),
            Vec::new(),
            tr!(
                "solve.equation.put_the_numbers_into_many_frac_b",
                many = many
            ),
            tr!("solve.equation.this_formula_works_for_every_quadratic_the"),
        );
    }
    let most = (d as f64).sqrt() as i128 + 1;
    let square = (1..=most).rev().find(|k| d % (k * k) == 0);
    let s = square.unwrap_or(1);
    let r = d / (s * s);
    if r == 1 {
        story.add(
            line(mixed(whole(-b), whole(s)), whole(2 * a)),
            Vec::new(),
            tr!("solve.equation.take_the_root_sqrt_d_s", d = d, s = s),
            tr!("solve.equation.because_s_cdot_s_d", s = s, d = d),
        );
        let [x, y] = [-b + s, -b - s];
        let values = [
            answer(x).ok_or(crate::interface::i18n::label(LARGE))?,
            answer(y).ok_or(crate::interface::i18n::label(LARGE))?,
        ];
        story.add(
            answers(name, values, style),
            Vec::new(),
            tr!("solve.equation.once_with_plus_once_with_minus"),
            tr!(
                "solve.equation.term_s_x_and_other_s_y",
                term = -b,
                s = s,
                x = x,
                other = -b,
                y = y,
                first = 2 * a
            ),
        );
        return Ok(End::Done(None));
    }
    let part = |count: i128| {
        if count == 1 {
            rooted(whole(r))
        } else {
            Node::product(vec![whole(count), rooted(whole(r))])
        }
    };
    let (what, why) = if s > 1 {
        (
            tr!(
                "solve.equation.simplify_the_root_sqrt_d_s_sqrt",
                d = d,
                s = s,
                r = r
            ),
            tr!(
                "solve.equation.d_current_cdot_r_and_sqrt_total",
                d = d,
                current = s * s,
                r = r,
                total = s * s,
                s = s
            ),
        )
    } else {
        (
            tr!("solve.equation.tidy_up").into(),
            tr!("solve.equation.work_out_the_sign_in_front_and").into(),
        )
    };
    story.add(
        line(mixed(whole(-b), part(s)), whole(2 * a)),
        Vec::new(),
        what,
        why,
    );
    let by = gcd(gcd(b, s), 2 * a);
    let top = mixed(whole(-b / by), part(s / by));
    let low = 2 * a / by;
    let after = if low == 1 {
        is(&many, top)
    } else {
        line(top, whole(low))
    };
    story.add(
        after,
        Vec::new(),
        tr!("solve.equation.divide_everything_by_by", by = by),
        tr!("solve.equation.dividing_the_top_and_the_bottom_by"),
    );
    let about = [1.0, -1.0].map(|sign| (-(b as f64) + sign * (d as f64).sqrt()) / (2 * a) as f64);
    let [x, y] = about.map(|value| {
        let near = Q::new((value * 1000.0).round() as i128, 1000).unwrap_or(Q::ZERO);
        decimal(near, style)
    });
    let note = if european {
        tr!(
            "solve.equation.that_is_name_1_approx_x_and",
            name = name,
            x = x,
            y = y
        )
    } else {
        tr!(
            "solve.equation.that_is_name_approx_x_or_name",
            name = name,
            x = x,
            y = y
        )
    };
    debug_assert!(about.iter().all(|x| {
        let square = a as f64 * x * x + b as f64 * x + c as f64;
        close(square, 0.0)
    }));
    Ok(End::Done(Some(note)))
}
