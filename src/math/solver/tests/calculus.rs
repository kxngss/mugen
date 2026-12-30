//! Limits, open integrals, more ways to integrate, exact sums, and partial derivatives.

use super::*;

fn refuses(problem: &str, task: &Task) {
    for style in BOTH {
        let offered = offers(problem, style).unwrap_or_default();
        assert!(!offered.contains(task), "{problem}");
    }
}

#[test]
fn limits_end_in_a_number_or_go_on_for_ever() {
    for (problem, wanted) in [
        (r"\lim_{x\to\infty}\frac{2x^2+1}{x^2-3}", "2"),
        (r"\lim_{x\to-\infty}\frac{x^3+1}{x^2-3}", r"-\infty"),
        (r"\lim_{x\to\infty}(x^3-5x^2)", r"\infty"),
        (r"\lim_{x\to 1}\frac{x^2-3x+2}{x^2-1}", r"-\frac{1}{2}"),
        (r"\lim_{x\to 0^+}\frac{1}{x}", r"\infty"),
        (r"\lim_{x\to 0^{-}}\frac{1}{x}", r"-\infty"),
        (r"\lim_{x\to 0}\frac{1}{x^2}", r"\infty"),
        (r"\lim_{x\to 0}\frac{\sin(3x)}{x}", "3"),
        (r"\lim_{x\to 0}\frac{1-\cos(x)}{x^2}", r"\frac{1}{2}"),
        (r"\lim_{x\to\infty}\left(1+\frac{2}{x}\right)^{3x}", "e^{6}"),
        (r"\lim_{x\to\infty}(\sqrt{x^2+x}-x)", r"\frac{1}{2}"),
        (r"\lim_{x\to-\infty}\frac{\sqrt{4x^2+1}}{x}", "-2"),
        (r"\lim_{x\to 0^+}x\ln(x)", "0"),
        (r"\lim_{x\to\infty}x^2e^{-x}", "0"),
        (r"\lim_{x\to\infty}(e^x-x)", r"\infty"),
        (r"\lim_{x\to\infty}\frac{\sin(x)}{x}", "0"),
        (r"\lim_{x\to\infty}\frac{1}{\ln(x)}", "0"),
        (r"\lim_{x\to-\infty}\arctan(x)", r"-\frac{\pi}{2}"),
        (r"\lim_{x\to 0^-}\frac{|x|}{x}", "-1"),
        (r"\lim_{x\to 0}\frac{x^2}{|x|}", "0"),
        (r"\lim_{h\to 0}\frac{(x+h)^2-x^2}{h}", "2x"),
        (r"\lim_{x\to a}\frac{x^2-a^2}{x-a}", "2a"),
        (r"3+\lim_{x\to 0}\frac{\sin(x)}{x}", "4"),
    ] {
        for style in BOTH {
            assert_eq!(answer(problem, style), wanted, "{problem} {style:?}");
            drawn(problem, style);
        }
    }
}

#[test]
fn a_limit_that_is_none_says_why() {
    for style in BOTH {
        for (problem, reason) in [
            (r"\lim_{x\to 0}\frac{1}{x}", "from the left"),
            (r"\lim_{x\to 0}\frac{|x|}{x}", "from the left"),
            (r"\lim_{x\to\infty}\sin(x)", "up and down"),
            (r"\lim_{x\to 0}\sin\left(\frac{1}{x}\right)", "up and down"),
        ] {
            let solution = first(problem, style).unwrap();
            assert!(solution.answer.is_none(), "{problem}");
            assert!(solution.note.unwrap().contains(reason), "{problem}");
        }
    }
    // Which way it goes depends on the sign of `a`.
    refuses(r"\lim_{x\to\infty}ax", &Task::Limit);
    refuses(r"\lim_{x\to\infty}e^{-ax}", &Task::Limit);
}

#[test]
fn a_limit_is_worked_out_the_way_a_teacher_would() {
    let all = lines(r"\lim_{x\to 1}\frac{x^2-3x+2}{x^2-1}", Style::European);
    assert_eq!(all[0], r"\lim_{x\to 1}\frac{(x-1)(x-2)}{(x-1)(x+1)}");
    assert_eq!(all[1], r"\lim_{x\to 1}\frac{x-2}{x+1}");
    let all = lines(r"\lim_{x\to\infty}\frac{2x^2+1}{x^2-3}", Style::American);
    assert_eq!(all[0], r"\lim_{x\to \infty}\frac{2+\frac{1}{x^{2}}}{1-\frac{3}{x^{2}}}");
    let all = lines(r"\lim_{x\to 0}\frac{\sin(3x)}{x}", Style::American);
    assert_eq!(all[0], r"3\lim_{x\to 0}\frac{\sin(3x)}{3x}");
}

#[test]
fn integrals_with_an_open_end_are_limits() {
    for (problem, wanted) in [
        (r"\int_1^{\infty}\frac{1}{x^2}dx", "1"),
        (r"\int_0^{\infty}xe^{-x}dx", "1"),
        (r"\int_{-\infty}^{\infty}\frac{1}{x^2+1}dx", r"\pi"),
        (r"\int_0^1\frac{1}{\sqrt{x}}dx", "2"),
        (r"\int_0^1\ln(x)dx", "-1"),
        (r"\int_1^{\infty}\frac{1}{x}dx", r"\infty"),
    ] {
        for style in BOTH {
            assert_eq!(answer(problem, style), wanted, "{problem} {style:?}");
            drawn(problem, style);
        }
    }
    let all = lines(r"\int_1^{\infty}\frac{1}{x^2}dx", Style::American);
    assert_eq!(all[0], r"\lim_{b\to \infty}\int_{1}^{b}\frac{1}{x^{2}}\,dx");
    let note = first(r"\int_1^{\infty}\frac{1}{x}dx", Style::American).unwrap().note.unwrap();
    assert!(note.contains("diverges"));
    // It has no value in the middle, which the ends do not show.
    refuses(r"\int_{-1}^1\frac{1}{x^2}dx", &Task::Area("x".into()));
}

#[test]
fn more_integrals_are_found_by_rules() {
    for (problem, wanted) in [
        (r"\int e^x\sin(x)dx", r"\frac{\sin(x)e^{x}}{2}-\frac{\cos(x)e^{x}}{2}+C"),
        (r"\int\sqrt{1-x^2}dx", r"\frac{\arcsin(x)}{2}+\frac{x\sqrt{1-x^{2}}}{2}+C"),
        (r"\int\frac{1}{(x^2+1)^2}dx", r"\frac{\arctan(x)}{2}+\frac{x}{2x^{2}+2}+C"),
        (r"\int\frac{1}{x^2+2x+5}dx", r"\frac{\arctan\left(\frac{x+1}{2}\right)}{2}+C"),
    ] {
        for style in BOTH {
            assert_eq!(answer(problem, style), wanted, "{problem} {style:?}");
        }
    }
    for style in BOTH {
        for problem in [
            r"\int e^{2x}\cos(3x)dx",
            r"\int\sqrt{x^2+1}dx",
            r"\int\sqrt{x^2-1}dx",
            r"\int x^2\sqrt{4-x^2}dx",
            r"\int\sqrt{5-4x-x^2}dx",
            r"\int\frac{1}{(x^2+4)^{\frac{3}{2}}}dx",
            r"\int\frac{1}{x(x^2+1)}dx",
            r"\int\frac{x^2+1}{(x-1)^2(x+2)}dx",
            r"\int\frac{4x+7}{x^2+2x+5}dx",
            r"\int\frac{1}{x^3+1}dx",
            r"\int\sin^3(x)\cos^2(x)dx",
            r"\int\cos^4(x)dx",
            r"\int\sin(3x)\cos(x)dx",
            r"\int\tan^2(x)dx",
            r"\int x\arctan(x)dx",
            r"\int\ln^2(x)dx",
        ] {
            assert!(answer(problem, style).ends_with("+C"), "{problem}");
            drawn(problem, style);
        }
    }
    refuses(r"\int e^{x^2}dx", &Task::Area("x".into()));
}

#[test]
fn long_sums_have_exact_values() {
    for (problem, wanted) in [
        (r"\sum_{k=1}^{20}(3k+2)", "670"),
        (r"\sum_{k=1}^{n}(2k-1)", "n^{2}"),
        (r"\sum_{k=1}^{n}k^2", r"\frac{n(n+1)(2n+1)}{6}"),
        (r"\sum_{k=5}^{10}k^2", "355"),
        (r"\sum_{k=0}^{n}q^k", r"\frac{1-q^{n+1}}{1-q}"),
        (r"\sum_{k=1}^{\infty}\frac{3}{10^k}", r"\frac{1}{3}"),
        (r"\sum_{k=0}^{\infty}\left(\frac{1}{2^k}+\frac{1}{3^k}\right)", r"\frac{7}{2}"),
        (r"\sum_{k=1}^{\infty}\frac{1}{k(k+1)}", "1"),
        (r"\sum_{k=1}^{\infty}\frac{1}{k(k+2)}", r"\frac{3}{4}"),
        (r"\sum_{k=1}^{n}\frac{1}{k(k+1)}", r"1-\frac{1}{n+1}"),
        (r"\sum_{k=1}^{\infty}(\sqrt{k+1}-\sqrt{k})", r"\infty"),
    ] {
        for style in BOTH {
            assert_eq!(answer(problem, style), wanted, "{problem} {style:?}");
            drawn(problem, style);
        }
    }
    for style in BOTH {
        for problem in [r"\sum_{k=0}^{\infty}2^k", r"\sum_{k=0}^{\infty}(-1)^k"] {
            let solution = first(problem, style).unwrap();
            assert!(solution.answer.is_none(), "{problem}");
            assert!(solution.note.unwrap().contains("do not shrink"), "{problem}");
        }
    }
    refuses(r"\sum_{k=1}^{\infty}\frac{1}{k}", &Task::Sum);
}

#[test]
fn partial_derivatives_keep_the_other_letters() {
    for (problem, wanted) in [
        (r"\frac{\partial}{\partial x}(x^2y+y^3)", "2xy"),
        (r"\frac{\partial^2}{\partial x\partial y}(x^2y^3)", "6xy^{2}"),
        (r"\frac{\partial^2}{\partial y^2}(x^2y^3)", "6x^{2}y"),
        (r"1+\frac{\partial}{\partial y}(x^2y^3)", "1+3x^{2}y^{2}"),
    ] {
        for style in BOTH {
            assert_eq!(answer(problem, style), wanted, "{problem} {style:?}");
            drawn(problem, style);
        }
    }
    let all = lines(r"\frac{\partial}{\partial x}(x^2y+y^3)", Style::European);
    assert!(all[0].contains(r"\frac{\partial}{\partial x}(x^{2}y)"), "{}", all[0]);
    // The orders above and below do not fit.
    assert!(first(r"\frac{\partial^2}{\partial x}(x^2y)", Style::American).is_err());
}
