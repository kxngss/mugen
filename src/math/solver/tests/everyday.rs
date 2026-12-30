//! Chains, cases, systems with inequalities or free letters, factorials, and derivatives inside
//! something longer.

use super::*;

#[test]
fn chains_and_systems_of_inequalities_end_in_one_line() {
    for (problem, wanted) in [
        ("-1<2x+1<5", "-1<x<2"),
        (r"-1\leq 3-2x<5", r"-1<x\leq 2"),
        (r"5\geq x+1>2", r"1<x\leq 4"),
        (r"1<\frac{x}{2}+1\leq 3", r"0<x\leq 4"),
        ("x<2x+1<5", "-1<x<2"),
        ("x+1>3;2x<10", "2<x<5"),
        (r"\begin{cases}x^2<9\\x+1>0\end{cases}", "-1<x<3"),
        (r"x+1\geq 3;x\leq 2", "x=2"),
        ("x^2=4;x>0", "x=2"),
    ] {
        for style in BOTH {
            assert_eq!(answer(problem, style), wanted, "{problem} {style:?}");
        }
    }
    assert_eq!(answer("1<x^2<9", Style::European), r"-3<x<-1;\quad 1<x<3");
    assert_eq!(answer("1<x^2<9", Style::American), r"-3<x<-1\text{ or }1<x<3");
    for style in BOTH {
        for problem in ["5<x<1", "x+1>3;x<0", "x^2>4;x^2<1"] {
            let solution = first(problem, style).unwrap();
            assert!(solution.answer.is_none(), "{problem}");
            assert!(solution.note.unwrap().starts_with("No solution"), "{problem}");
        }
        let all = first("x^2>-1;x^2>-2", style).unwrap();
        assert!(all.note.unwrap().starts_with("Every number works"));
    }
}

#[test]
fn a_chain_is_solved_the_way_the_style_does_it() {
    let american = lines("-1<2x+1<5", Style::American);
    assert_eq!(american[1], "-2<2x<4");
    let european = lines("-1<2x+1<5", Style::European);
    assert_eq!(european[0], r"\begin{cases}-1<2x+1\\2x+1<5\end{cases}");
}

#[test]
fn an_inequality_with_another_letter_comes_apart_into_cases() {
    let solved = |problem: &str, style| {
        solve(problem, &Task::Solve("x".into()), style).unwrap().answer.unwrap().tex
    };
    for style in BOTH {
        assert_eq!(
            solved("ax>1", style),
            r"\begin{cases}a>0:\quad x>\frac{1}{a}\\a<0:\quad x<\frac{1}{a}\\a=0:\quad x\in \emptyset\end{cases}"
        );
        assert_eq!(
            solved("ax-x<2", style),
            r"\begin{cases}a>1:\quad x<\frac{2}{a-1}\\a<1:\quad x>\frac{2}{a-1}\\a=1:\quad x\in \mathbb{R}\end{cases}"
        );
        // Whether anything fits where `a` is zero depends on `b`.
        let both = solved(r"ax\geq b", style);
        assert!(both.contains(r"a=0,\; b\leq 0:\quad x\in \mathbb{R}"), "{both}");
        assert!(both.contains(r"a=0,\; b>0:\quad x\in \emptyset"), "{both}");
        assert_eq!(
            solved(r"\frac{x}{a}>1", style),
            r"\begin{cases}a>0:\quad x>a\\a<0:\quad x<a\end{cases}"
        );
    }
}

#[test]
fn what_equations_leave_open_gets_a_letter_of_its_own() {
    for (problem, wanted) in [
        ("x+y=1;2x+2y=2", r"x=1-t,\quad y=t"),
        ("x+y+z=1;2x+2y+2z=2;x-y=0", r"x=t,\quad y=t,\quad z=1-2t"),
        ("x+y+z=6;x-y=1", r"x=1+t,\quad y=t,\quad z=5-2t"),
        ("x+y=3;x-y=1;2x+y=5", r"x=2,\quad y=1"),
    ] {
        assert_eq!(answer(problem, Style::American), wanted, "{problem}");
        assert_eq!(answer(problem, Style::European), wanted.replace(',', ";"), "{problem}");
    }
    for style in BOTH {
        let note = first("x+y+z=6;x-y=1", style).unwrap().note.unwrap();
        assert_eq!(note, "$t$ stands for any number.");
        for problem in ["x+y=3;x-y=1;2x+y=6", "x+y+z=1;x+y+z=2"] {
            let solution = first(problem, style).unwrap();
            assert!(solution.answer.is_none(), "{problem}");
            assert!(solution.note.unwrap().starts_with("No solution"), "{problem}");
        }
    }
}

#[test]
fn factorials_and_binomial_coefficients_are_written_out() {
    for (problem, wanted) in [
        ("5!", "120"),
        ("0!", "1"),
        ("3!+2!", "8"),
        (r"\frac{20!}{18!}", "380"),
        (r"\frac{3!}{5!}", r"\frac{1}{20}"),
        (r"\frac{(n+1)!}{n!}", "n+1"),
        (r"\binom{5}{2}", "10"),
        (r"\binom{2}{5}", "0"),
        (r"\binom{20}{10}", "184756"),
        (r"\binom{n}{2}", r"\frac{n^{2}-n}{2}"),
        (r"\binom{n}{2}=10", "n=5"),
    ] {
        for style in BOTH {
            assert_eq!(answer(problem, style), wanted, "{problem} {style:?}");
        }
    }
}

#[test]
fn a_derivative_may_stand_inside_something_longer() {
    for (problem, wanted) in [
        (r"1+\frac{d}{dx}x^2", "1+2x"),
        (r"x\frac{d}{dx}(x^2)-\frac{d}{dx}\sin(x)", r"2x^{2}-\cos(x)"),
        (r"2\cdot\frac{d}{dt}(t^3)", "6t^{2}"),
    ] {
        for style in BOTH {
            assert_eq!(answer(problem, style), wanted, "{problem} {style:?}");
        }
    }
}

#[test]
fn what_can_be_read_in_two_ways_is_still_refused() {
    for style in BOTH {
        for problem in [
            // One sign turns back, so this says two things about the middle and none about the ends.
            "1<x>3",
            "1<x<3",
            // It may be a system without an answer, or an answer with two parts.
            "x<-2;x>2",
            // Which of the letters is known?
            "x+y=a;x-y=1",
            "y=2x;y>1",
            "3!!",
            "2^3!",
            "(-3)!",
            "20!",
            r"\frac{d}{dx}(x^2)+\frac{d}{dy}(y^2)",
        ] {
            let why = first(problem, style).err();
            assert!(why.is_some_and(|why| !why.is_empty()), "{problem} {style:?}");
        }
    }
}

#[test]
fn every_line_of_these_can_be_drawn() {
    for style in BOTH {
        for problem in ["a^2x>b", "1<x^2<9", "x+y=1;2x+2y=2", r"\binom{n}{2}=10"] {
            drawn(problem, style);
        }
    }
}
