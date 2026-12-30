//! Checks answers, the steps to them, notation, and refusing what is not clear.

use super::check::holds;
use super::*;

mod calculus;
mod differential;
mod everyday;
mod imaginary;
mod matrices;

const BOTH: [Style; 2] = [Style::European, Style::American];

/// Does the first thing that can be done with a formula, or what is wanted for it.
fn first(source: &str, style: Style) -> Result<Solution, String> {
    let all = offers(source, style)?;
    let task = if all.contains(&Task::Factor) && source.contains("5x+6") {
        &Task::Factor
    } else {
        &all[0]
    };
    solve(source, task, style)
}

fn answer(source: &str, style: Style) -> String {
    let solution = first(source, style).unwrap_or_else(|why| panic!("{source}: {why}"));
    solution.answer.unwrap_or_else(|| panic!("{source}: no answer")).tex
}

fn lines(source: &str, style: Style) -> Vec<String> {
    let steps = first(source, style).unwrap().steps;
    steps.into_iter().map(|step| step.after.tex).collect()
}

/// Makes sure that every line of all solutions of a problem can be set.
fn drawn(source: &str, style: Style) {
    use crate::object::math::{Look, set};
    for task in offers(source, style).unwrap() {
        for step in solve(source, &task, style).unwrap().steps {
            let tex = step.after.tex;
            assert!(set(&tex, &[], &Look::default()).is_ok(), "{source}: {tex}");
        }
    }
}

#[test]
fn problems_and_their_answers_are_the_same_in_both_styles() {
    for (problem, wanted) in [
        ("3x+5=20", "x=5"),
        ("5(x-2)=3x+4", "x=7"),
        ("2(x+3)-4x=3(x-1)", r"x=\frac{9}{5}"),
        ("-2x+1>7", "x<-3"),
        ("x^2-2x+1=0", "x=1"),
        (r"\begin{cases}2x+y=5\\x-y=1\end{cases}", r"\begin{cases}x=2\\y=1\end{cases}"),
        (r"\frac{1}{2}+\frac{1}{3}", r"\frac{5}{6}"),
        ("(2+3)^2-4", "21"),
        ("-3^2", "-9"),
        ("(x+1)(x+2)", "x^{2}+3x+2"),
        ("x^2+5x+6", "(x+2)(x+3)"),
        (r"\frac{d}{dx}(x^2+3x)", "2x+3"),
        ("$2+2$", "4"),
        ("3+(-5)", "-2"),
        ("2-(-3)", "5"),
        (r"3\cdot(-2)+(4)", "-2"),
        (r"6\div 3", "2"),
        (r"\sqrt{12}+\sqrt{27}", r"5\sqrt{3}"),
        (r"10-4\cdot 2^2", "-6"),
    ] {
        for style in BOTH {
            assert_eq!(answer(problem, style), wanted, "{problem} {style:?}");
        }
    }
}

#[test]
fn answers_are_written_the_way_the_style_writes_them() {
    for (problem, european, american) in [
        ("x^2+5x+6=0", r"x_{1}=-2;\quad x_{2}=-3", r"x=-2\text{ or }x=-3"),
        ("x^2+4x=5", r"x_{1}=1;\quad x_{2}=-5", r"x=1\text{ or }x=-5"),
        ("x^2+5x=0", r"x_{1}=0;\quad x_{2}=-5", r"x=0\text{ or }x=-5"),
        (
            "6x^2=x+1",
            r"x_{1}=\frac{1}{2};\quad x_{2}=-\frac{1}{3}",
            r"x=\frac{1}{2}\text{ or }x=-\frac{1}{3}",
        ),
        (
            "x^2+x-1=0",
            r"x_{1,2}=\frac{-1\pm \sqrt{5}}{2}",
            r"x=\frac{-1\pm \sqrt{5}}{2}",
        ),
        ("x^2-6x+7=0", r"x_{1,2}=3\pm \sqrt{2}", r"x=3\pm \sqrt{2}"),
        ("x+y=1;2x-y=2", r"x=1;\quad y=0", r"x=1,\quad y=0"),
        ("y=x^2+3x", "y'=2x+3", r"\frac{dy}{dx}=2x+3"),
    ] {
        assert_eq!(answer(problem, Style::European), european, "{problem}");
        assert_eq!(answer(problem, Style::American), american, "{problem}");
    }
}

#[test]
fn a_comma_is_what_the_style_says_it_is() {
    assert_eq!(answer("1,5x=3", Style::European), "x=2");
    assert_eq!(answer("1.5x=3", Style::American), "x=2");
    assert_eq!(answer("0,5x+y=2; x-y=1", Style::European), r"x=2;\quad y=1");
    assert_eq!(answer("0.5x+y=2, x-y=1", Style::American), r"x=2,\quad y=1");
    assert_eq!(answer("x+y=1,2x-y=2", Style::European), r"x=1;\quad y=0");
    assert_eq!(answer("x+0,5=2", Style::European), "x=1{,}5");
    assert_eq!(answer("x+0.5=2", Style::American), "x=1.5");
    assert!(first("1,5", Style::American).is_err());

    assert_eq!(typed("1,5", Style::European).as_deref(), Some("1{,}5"));
    assert_eq!(typed(" -1.5 ", Style::American).as_deref(), Some("-1.5"));
    assert_eq!(typed("3", Style::American).as_deref(), Some("3"));
    for wrong in ["", "x", "1.", "1.2.3", "--2", "1e9"] {
        assert_eq!(typed(wrong, Style::European), None, "{wrong}");
    }
}

#[test]
fn no_answer_comes_with_a_reason() {
    for style in BOTH {
        for (problem, reason) in [
            ("x=x+1", "No solution"),
            ("2(x+1)=2x+2", "Every number works"),
            ("x^2=-4", "No real solution"),
            ("x^2+x+1=0", "No real solution"),
            ("x+y=1;x+y=2", "No solution"),
        ] {
            let solution = first(problem, style).unwrap();
            assert!(solution.answer.is_none(), "{problem}");
            let note = solution.note.unwrap();
            assert!(note.starts_with(reason), "{problem}: {note}");
        }
    }
}

#[test]
fn it_refuses_instead_of_guessing() {
    for style in BOTH {
        for problem in [
            r"\frac{0}{0}",
            r"\frac{1}{x-x}",
            r"\int x",
            r"\int e^{x^2} dx",
            r"\int_{-1}^{1}\frac{1}{x} dx",
            r"\sin(x)+x=y",
            "2^x=x",
            "x_1=2+3",
            r"\frac{d}{dx}|x|",
            "x=3",
            "x+1",
            "3x+",
            r"\sqrt{x}+x=y",
            "",
        ] {
            let why = first(problem, style).err();
            assert!(why.is_some_and(|why| !why.is_empty()), "{problem} {style:?}");
        }
    }
}

#[test]
fn each_step_starts_where_the_last_one_ended() {
    for style in BOTH {
        for problem in [
            "5(x-2)=3x+4",
            "x^2-6x+7=0",
            r"\sqrt{12}+\sqrt{27}",
            r"10-4\cdot 2^2",
            r"\begin{cases}2x+y=5\\x-y=1\end{cases}",
        ] {
            let steps = first(problem, style).unwrap().steps;
            assert_eq!(steps[0].before.tex, problem);
            for pair in steps.windows(2) {
                assert_eq!(pair[0].after.tex, pair[1].before.tex);
                assert_ne!(pair[1].after.tex, pair[1].before.tex);
            }
            assert!(steps.iter().all(|step| !step.what.is_empty() && !step.why.is_empty()));
        }
    }
}

#[test]
fn equations_with_known_roots_come_out_right() {
    for style in BOTH {
        for a in (-4..=4).filter(|a| *a != 0) {
            for p in -5..=5 {
                let linear = format!("{a}x+({p})={}", a * 3 + p);
                assert_eq!(answer(&linear, style), "x=3", "{linear}");
                for q in [-3, 0, 2] {
                    let problem = format!("{a}x^2+({})x+({})=0", -a * (p + q), a * p * q);
                    let found = answer(&problem, style).replace(r"\quad", "");
                    let mut roots: Vec<i32> = found
                        .split([';', '}'])
                        .flat_map(|part| part.split(r"\text{ or "))
                        .filter_map(|part| part.split_once('=')?.1.trim().parse().ok())
                        .collect();
                    let mut wanted = vec![p, q];
                    for all in [&mut roots, &mut wanted] {
                        all.sort();
                        all.dedup();
                    }
                    assert_eq!(roots, wanted, "{problem}: {found}");
                }
            }
        }
    }
}

#[test]
fn the_methods_are_those_of_the_style() {
    let european = |problem| lines(problem, Style::European);
    let american = |problem| lines(problem, Style::American);
    assert_eq!(european("3x+5=20"), ["3x=20-5", "3x=15", r"x=\frac{15}{3}", "x=5"]);
    assert_eq!(
        european("5x-10=3x+4"),
        ["5x-3x=4+10", "2x=14", r"x=\frac{14}{2}", "x=7"]
    );
    assert_eq!(
        american("3x+5=20"),
        ["3x+5-5=20-5", "3x=15", r"\frac{3x}{3}=\frac{15}{3}", "x=5"]
    );
    assert!(european("x^2+5x+6=0").contains(&r"\Delta=1".into()));
    let formula = r"x=\frac{-5\pm \sqrt{5^{2}-4\cdot 1\cdot 6}}{2\cdot 1}";
    assert_eq!(american("x^2+5x+6=0")[0], formula);

    let hops = first("3x+5=20", Style::European).unwrap().steps;
    assert_eq!(hops.iter().map(|step| step.hop).collect::<Vec<_>>(), [true, false, true, false]);
    let still = first("3x+5=20", Style::American).unwrap().steps;
    assert!(still.iter().all(|step| !step.hop));
}

#[test]
fn every_line_of_a_linear_solution_means_the_same() {
    let points = [
        -9.0, -6.0, -3.0, -2.0, 0.3, 1.5, 2.0, 3.0, 5.0, 6.0, 7.0, 40.0, 4.0 / 3.0,
    ];
    for style in BOTH {
        for problem in [
            "3x+5=20",
            "5(x-2)=3x+4",
            "7=2x+1",
            "-x+3=5",
            "-2x+1>7",
            "-x+3<5",
            r"4-3x\geq 2x-6",
            r"\frac{x}{2}+\frac{1}{3}=1",
            r"\frac{2x}{3}=4",
            r"-\frac{x}{3}=2",
            "x=x+1",
            "2(x+1)=2x+2",
        ] {
            let given = read::read(problem, style).unwrap().node;
            for line in lines(problem, style) {
                let after = read::read(&line, style).unwrap().node;
                for x in points {
                    let of = |_: &str| Some(x);
                    let (is, was) = (holds(&after, &of), holds(&given, &of));
                    assert_eq!(is, was, "{problem} {style:?}: {line} at {x}");
                }
            }
        }
    }
}

#[test]
fn fractions_roots_and_higher_powers_are_solved_too() {
    for (problem, european, american) in [
        (
            r"\frac{2x+1}{x-3}-\frac{x-2}{x+3}=2+\frac{13x+3}{x^2-9}",
            "x=-4",
            "x=-4",
        ),
        (r"\frac{1}{x}=2", r"x=\frac{1}{2}", r"x=\frac{1}{2}"),
        (r"\frac{1}{2x}+\frac{1}{3}=1", r"x=\frac{3}{4}", r"x=\frac{3}{4}"),
        (r"x+\frac{6}{x}=5", r"x_{1}=3;\quad x_{2}=2", r"x=3\text{ or }x=2"),
        (r"\sqrt{x}=2", "x=4", "x=4"),
        (r"\sqrt{x+1}=x-1", "x=3", "x=3"),
        (r"\sqrt{x+5}+\sqrt{x}=5", "x=4", "x=4"),
        (r"\sqrt[3]{x-1}=2", "x=9", "x=9"),
        (r"\frac{6}{\sqrt{x}}=3", "x=4", "x=4"),
        ("x^3=8", "x=2", "x=2"),
        ("x^3=5", r"x=\sqrt[3]{5}", r"x=\sqrt[3]{5}"),
        ("x^4=16", r"x_{1}=2;\quad x_{2}=-2", r"x=2\text{ or }x=-2"),
        (
            "x^3-6x^2+11x-6=0",
            r"x_{1}=1;\quad x_{2}=2;\quad x_{3}=3",
            r"x=1\text{ or }x=2\text{ or }x=3",
        ),
        ("x^3-3x^2+3x-1=0", "x=1", "x=1"),
    ] {
        assert_eq!(answer(problem, Style::European), european, "{problem}");
        assert_eq!(answer(problem, Style::American), american, "{problem}");
    }
    for style in BOTH {
        for problem in [
            r"\sqrt{x}=-2",
            r"\frac{x}{x-1}=\frac{1}{x-1}",
            r"\frac{x^2-9}{x-3}=6",
        ] {
            let solution = first(problem, style).unwrap();
            assert!(solution.answer.is_none(), "{problem}");
            assert!(solution.note.unwrap().starts_with("No solution"), "{problem}");
        }
        let resistors = r"\frac{1}{r}=\frac{1}{a}+\frac{1}{b}";
        let solution = solve(resistors, &Task::Solve("r".into()), style).unwrap();
        assert!(solution.answer.unwrap().tex.starts_with("r="));
    }
}

#[test]
fn exponents_logarithms_and_absolute_values_are_solved_too() {
    for (problem, wanted) in [
        ("2^x=8", "x=3"),
        (r"3\cdot 2^{x+1}=24", "x=2"),
        ("2^x=4^{x-1}", "x=2"),
        ("5^x=7", r"x=\log_{5}(7)"),
        ("e^{2x}=3e^x", r"x=\ln(3)"),
        ("4^x-3\\cdot 2^x-4=0", "x=2"),
        (r"\ln(x)=2", "x=e^{2}"),
        (r"\log_2(x)+\log_2(x-2)=3", "x=4"),
        (r"\ln(x)=\ln(2x-1)", "x=1"),
        (r"\log(100)", "2"),
        (r"|x-1|=2x", r"x=\frac{1}{3}"),
    ] {
        for style in BOTH {
            assert_eq!(answer(problem, style), wanted, "{problem} {style:?}");
        }
    }
    for (problem, wanted) in [
        ("|x|=3", r"x=3\text{ or }x=-3"),
        ("e^{2x}-3e^x+2=0", r"x=\ln(2)\text{ or }x=0"),
        (r"(\ln(x))^2-\ln(x)=0", r"x=1\text{ or }x=e"),
    ] {
        assert_eq!(answer(problem, Style::American), wanted, "{problem}");
    }
    for style in BOTH {
        let four = first("x^4-5x^2+6=0", style).unwrap().answer.unwrap().tex;
        assert_eq!(four.matches(r"\sqrt").count(), 4, "{four}");
        for problem in ["|x|=-3", "2^x=-1", r"\ln(x)=\ln(x-1)"] {
            let solution = first(problem, style).unwrap();
            assert!(solution.answer.is_none(), "{problem}");
            assert!(solution.note.unwrap().starts_with("No solution"), "{problem}");
        }
    }
}

#[test]
fn inequalities_have_answers_with_several_parts() {
    for (problem, wanted) in [
        ("x^2>4", r"x<-2\text{ or }x>2"),
        ("x^2<4", "-2<x<2"),
        (r"x^2-5x+6\leq 0", r"2\leq x\leq 3"),
        (r"\frac{1}{x}>2", r"0<x<\frac{1}{2}"),
        (r"\frac{x+1}{x-2}\leq 0", r"-1\leq x<2"),
        ("|x|<3", "-3<x<3"),
        (r"\sqrt{x}<3", r"0\leq x<9"),
        ("x^2>0", r"x<0\text{ or }x>0"),
        (r"x^2\leq 0", "x=0"),
    ] {
        assert_eq!(answer(problem, Style::American), wanted, "{problem}");
    }
    for (problem, reason) in [("x^2<-1", "No solution"), ("x^2>-1", "Every number works")] {
        let solution = first(problem, Style::American).unwrap();
        assert!(solution.note.unwrap().starts_with(reason), "{problem}");
    }
}

#[test]
fn larger_systems_and_derivatives_of_functions_come_out_right() {
    for (problem, wanted) in [
        ("x+y+z=6;2x-y+z=3;x+2y-z=2", r"x=1,\quad y=2,\quad z=3"),
        (r"\frac{d}{dx}\sin(x)", r"\cos(x)"),
        (r"\frac{d}{dx}e^{2x}", "2e^{2x}"),
        (r"\frac{d}{dx}(x\ln(x))", r"\ln(x)+1"),
    ] {
        assert_eq!(answer(problem, Style::American), wanted, "{problem}");
    }
    for (problem, reason) in [
        ("x+y+z=1;x+y+z=2;x-y=0", "No solution"),
        ("x+y+z=1;2x+2y+2z=2;x-y=0", "These equations"),
        ("x+y=1;2x+2y=2", "Both equations say the same"),
    ] {
        let note = first(problem, Style::American).unwrap().note.unwrap();
        assert!(note.starts_with(reason), "{problem}: {note}");
    }
}

#[test]
fn angles_are_found_with_every_round() {
    for (problem, wanted) in [
        (r"\sin(x)=1", r"x=\frac{\pi}{2}+2\pi k"),
        (r"\cos(x)=0", r"x=\frac{\pi}{2}+\pi k"),
        (r"2\sin(x)=1", r"x=\frac{\pi}{6}+2\pi k\text{ or }x=\frac{5\pi}{6}+2\pi k"),
        (r"\sin(2x)=0", r"x=\frac{\pi k}{2}"),
        (r"\sin(x)=\cos(x)", r"x=\frac{\pi}{4}+\pi k"),
        (r"\arcsin(x)=\frac{\pi}{6}", r"x=\frac{1}{2}"),
        (r"\sin(\frac{\pi}{3})", r"\frac{\sqrt{3}}{2}"),
    ] {
        assert_eq!(answer(problem, Style::American), wanted, "{problem}");
    }
    for style in BOTH {
        for problem in [
            r"(\sin(x))^2-\sin(x)=0",
            r"2(\cos(x))^2+\sin(x)=1",
            r"\sin(2x)=\cos(x)",
            r"\sin(3x+1)=\frac{1}{3}",
        ] {
            let solution = first(problem, style).unwrap();
            assert!(solution.note.unwrap().contains("$k$"), "{problem}");
        }
        let solution = first(r"\sin(x)=2", style).unwrap();
        assert!(solution.note.unwrap().starts_with("No solution"));
    }
}

#[test]
fn what_no_rule_solves_is_found_by_trying() {
    for style in BOTH {
        assert_eq!(answer("x^3=x+1", style).replace("{,}", "."), r"x\approx 1.3247");
        assert_eq!(answer(r"\cos(x)=x", style).replace("{,}", "."), r"x\approx 0.7391");
    }
    let three = answer("2^x=x^2", Style::American);
    assert_eq!(three, r"x\approx -0.7667\text{ or }x=2\text{ or }x=4");
    assert_eq!(answer("xe^x-e^x=0", Style::American), "x=1");
}

#[test]
fn curves_meet_where_they_should() {
    for style in BOTH {
        for (problem, points) in [
            ("x^2+y^2=25;x+y=7", 2),
            ("y=x^2;y=x+2", 2),
            ("xy=6;x+y=5", 2),
            ("x^2+y^2=25;x^2-y^2=7", 4),
        ] {
            let found = answer(problem, style);
            assert_eq!(found.matches("x_").count(), points, "{problem}: {found}");
        }
        assert!(first("y=x^2;y=x-5", style).unwrap().answer.is_none());
    }
    assert_eq!(answer("y=x^2;y=2x-1", Style::American), r"x=1,\quad y=1");
}

#[test]
fn integrals_are_worked_out() {
    for (problem, wanted) in [
        (r"\int x dx", r"\frac{x^{2}}{2}+C"),
        (r"\int (3x^2+2x) dx", "x^{3}+x^{2}+C"),
        (r"\int \cos(x)\,dx", r"\sin(x)+C"),
        (r"\int_0^1 x^2 dx", r"\frac{1}{3}"),
        (r"\int_{0}^{\pi}\sin(x) dx", "2"),
        (r"\int_1^e \frac{1}{x} dx", "1"),
    ] {
        for style in BOTH {
            assert_eq!(answer(problem, style), wanted, "{problem} {style:?}");
        }
    }
    // The check on every answer takes the slope of these.
    for style in BOTH {
        for problem in [
            r"\int \frac{1}{x} dx",
            r"\int \sqrt{x} dx",
            r"\int \frac{1}{\sqrt{x}} dx",
            r"\int (2x+1)^{10} dx",
            r"\int e^{3x} dx",
            r"\int 2^x dx",
            r"\int xe^x dx",
            r"\int x^2\sin(x) dx",
            r"\int \ln(x) dx",
            r"\int x\ln(x) dx",
            r"\int xe^{x^2} dx",
            r"\int \frac{x}{x^2+1} dx",
            r"\int \frac{1}{x^2+4} dx",
            r"\int \frac{1}{x^2-1} dx",
            r"\int \frac{x^2}{x+1} dx",
            r"\int \sin(x)\cos(x) dx",
            r"\int \sin^2(x) dx",
        ] {
            assert!(answer(problem, style).ends_with("+C"), "{problem}");
        }
    }
}

#[test]
fn long_mixed_equations_are_worked_out_as_numbers() {
    let long = r"\[
\begin{aligned}
&\frac{d^3}{dx^3}
\left[
e^{x^2}\ln\left(1+x^4\right)
\right]
+\int_0^x
\frac{t^5\sin(t^2)}{\sqrt{1+t^6}}\,dt
\\[6pt]
&+\sum_{n=1}^{\infty}
\frac{(-1)^n x^{2n+1}}{n^3+2n^2+5}
+\lim_{h\to 0}
\frac{\ln(1+xh+h^2)-xh}{h^2}
\\[6pt]
&+\sqrt[3]{x^6+7x^4+13x^2+29}
+\frac{e^{i\pi x}-\cos(\pi x)}{1+x^2}
\\[6pt]
&=
\frac{(x^4+3x^2+7)^3}{\sqrt{x^8+5x^6+11}}
+\int_1^{x^2+1}
\frac{\ln(t^2+1)}{t^3+4t+1}\,dt
\\[6pt]
&+\frac{d^2}{dx^2}
\left[
\frac{\sin(x^3)+\cos(x^2)}{e^{-x}+x^4+1}
\right]
+\sum_{k=1}^{25}
\frac{k^2+3k+1}{(k+x^2)^3}
\end{aligned}
\]";
    for style in BOTH {
        let solution = first(long, style).unwrap();
        assert!(solution.answer.is_none());
        let note = solution.note.unwrap().replace("{,}", ".");
        for part in ["No solution", "x=-1", "-142.", "328.2", "4.07", "113.2", "322.5"] {
            assert!(note.contains(part), "{part}: {note}");
        }
        for (problem, wanted) in [
            (r"\int_0^x t\,dt+\frac{d}{dx}(x^2)=2.5", "=1"),
            (r"\sum_{n=0}^{\infty}\frac{x^n}{2^n}=3", "1.3333"),
            (r"\lim_{h\to 0}\frac{(x+h)^2-x^2}{h}=5", "2.5"),
            (r"\sum_{k=1}^{10}k", "55"),
            (r"\sum_{n=1}^{\infty}\frac{1}{n^2}", "1.6449"),
            (r"\lim_{h\to 0}\frac{\sin(h)}{h}", "1"),
            (r"\frac{d^2}{dx^2}(x^3)", "6x"),
        ] {
            let problem = match style {
                Style::European => problem.replace('.', ","),
                Style::American => problem.into(),
            };
            let found = answer(&problem, style).replace("{,}", ".").replace(r"\approx ", "=");
            assert!(found.contains(wanted), "{problem}: {found}");
        }
        assert!(first(r"\sum_{n=1}^{\infty}\frac{1}{n}", style).is_err());
    }
}

#[test]
fn a_formula_with_several_letters_can_be_solved_for_each() {
    for style in BOTH {
        let solve_for = |name: &str| {
            let solution = solve("2x+y=5", &Task::Solve(name.into()), style).unwrap();
            solution.answer.unwrap().tex
        };
        assert_eq!(solve_for("y"), "y=5-2x");
        assert!(solve_for("x").starts_with("x="));
        let with = solve("ax=b", &Task::Solve("x".into()), style).unwrap();
        assert!(with.note.unwrap().contains("$a$ is not $0$"));
    }
}

#[test]
fn a_line_knows_who_wrote_what() {
    let node = Node::sum(vec![
        Node::product(vec![Node::whole(3), Node::var("x")]),
        Node::whole(5),
    ]);
    let line = Line::of(&node, Style::European);
    assert_eq!(line.tex, "3x+5");
    let terms = node.terms();
    assert_eq!(line.owner(&(3..4)), Some(terms[1].id));
    assert_eq!(line.owner(&(1..2)), Some(terms[0].parts()[1].id));
    assert_eq!(line.owner(&(2..3)), Some(node.id));
    assert!(line.within(&(1..2), &[terms[0].id]));
}
