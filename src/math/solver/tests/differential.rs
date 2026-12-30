//! Differential equations of the first and second order, with and without values that are given.

use super::*;

fn steps(problem: &str, style: Style) -> Vec<String> {
    let task = &offers(problem, style).unwrap()[0];
    solve(problem, task, style).unwrap().steps.into_iter().map(|step| step.after.tex).collect()
}

fn all_are(problems: &[(&str, &str)]) {
    for (problem, wanted) in problems {
        for style in BOTH {
            assert_eq!(answer(problem, style), *wanted, "{problem} {style:?}");
            drawn(problem, style);
        }
    }
}

#[test]
fn equations_of_the_first_order_are_solved() {
    all_are(&[
        ("y'=2y", "y=Ce^{2x}"),
        ("y'=2x", "y=x^{2}+C"),
        ("y'=xy", r"y=Ce^{\frac{x^{2}}{2}}"),
        ("xy'=y", "y=Cx"),
        (r"y'=\frac{x}{y}", r"y=\pm \sqrt{x^{2}+C}"),
        (r"\frac{dy}{dx}=1+y^2", r"y=\tan(x+C)"),
        (r"\frac{dy}{dt}=ky", "y=Ce^{kt}"),
        ("y'=e^{x-y}", r"y=\ln(e^{x}+C)"),
        ("y'=x+y", "y=-x-1+Ce^{x}"),
        (r"y'+\frac{y}{x}=x", r"y=\frac{x^{2}}{3}+\frac{C}{x}"),
        (r"\dot{x}=-3x+6", "x=2+Ce^{-3t}"),
        ("f'(x)=2f(x)+1", r"f=-\frac{1}{2}+Ce^{2x}"),
        ("T'=-k(T-20)", "T=20+Ce^{-kx}"),
    ]);
}

#[test]
fn equations_of_the_second_order_are_solved() {
    all_are(&[
        ("y''-3y'+2y=0", "y=C_{1}e^{2x}+C_{2}e^{x}"),
        ("y''+2y'+y=0", "y=(C_{1}+C_{2}x)e^{-x}"),
        ("y''+2y'+5y=0", r"y=e^{-x}(C_{1}\cos(2x)+C_{2}\sin(2x))"),
        (r"\frac{d^2y}{dx^2}+4y=0", r"y=C_{1}\cos(2x)+C_{2}\sin(2x)"),
        (r"y''+\omega^2y=0", r"y=C_{1}\cos(\omega x)+C_{2}\sin(\omega x)"),
        ("y''=6x", "y=x^{3}+C_{1}x+C_{2}"),
        ("y''-3y'+2y=e^x", "y=C_{1}e^{2x}+C_{2}e^{x}-xe^{x}"),
        ("y''+y=x^2", r"y=C_{1}\cos(x)+C_{2}\sin(x)+x^{2}-2"),
        (r"y''+y=\sin(x)", r"y=C_{1}\cos(x)+C_{2}\sin(x)-\frac{x\cos(x)}{2}"),
    ]);
}

#[test]
fn given_values_settle_the_constants() {
    all_are(&[
        ("y'=2y,y(0)=3", "y=3e^{2x}"),
        (r"\begin{cases}y'=y+x\\y(0)=1\end{cases}", "y=-x-1+2e^{x}"),
        (r"y'=\frac{x}{y},y(0)=-2", r"y=-\sqrt{x^{2}+4}"),
        (r"y'=y(1-y),y(0)=\frac{1}{2}", r"y=\frac{e^{x}}{e^{x}+1}"),
        ("y''-y=0,y(0)=1,y'(0)=0", r"y=\frac{e^{x}}{2}+\frac{e^{-x}}{2}"),
        ("y''+4y=0,y(0)=1,y'(0)=2", r"y=\cos(2x)+\sin(2x)"),
        ("y''=2,y(0)=1,y'(0)=2", "y=x^{2}+2x+1"),
    ]);
}

#[test]
fn both_styles_have_their_own_method() {
    let european = steps("y'+2y=e^x", Style::European);
    assert!(european.contains(&"y=C(x)e^{-2x}".into()), "{european:?}");
    let american = steps("y'+2y=e^x", Style::American);
    assert!(american.contains(&r"\frac{d}{dx}(e^{2x}y)=e^{3x}".into()), "{american:?}");
    assert!(steps("y''-y=0", Style::European).contains(&r"\lambda^{2}-1=0".into()));
    assert!(steps("y''-y=0", Style::American).contains(&"r^{2}-1=0".into()));
}

#[test]
fn a_constant_solution_that_was_divided_away_is_told() {
    for style in BOTH {
        let task = &offers("y'=xy^2", style).unwrap()[0];
        assert!(solve("y'=xy^2", task, style).unwrap().note.unwrap().contains("$y=0$"));
    }
}

#[test]
fn a_wrong_function_is_no_solution() {
    let equation = read::read("y'=2y", Style::American).unwrap().node;
    for (wrong, right) in [("y=Ce^{2x}", true), ("y=Ce^{3x}", false), ("y=e^{2x}+C", false), ("y=e^{2x}", false)] {
        let line = read::read(wrong, Style::American).unwrap().node;
        assert_eq!(differential_check::fits(&equation, ["y", "x"], &line), Some(right), "{wrong}");
    }
}

#[test]
fn it_refuses_differential_equations_it_cannot_solve_or_read() {
    for problem in [
        "y'",
        "y'=x^2+y^2",
        "y''+xy=0",
        "y'''=y",
        "y'+z'=1",
        "y'=y(2)",
        r"y'=\sin(xy)",
        // The root ends where the formula goes on.
        r"y'=2\sqrt{y}",
        // Too few values, and too many.
        "y''=y,y(0)=1",
        "y'=y,y(0)=1,y(1)=2",
        "y'=2y,y'(0)=1",
        // No value of the constant does this.
        r"y'=e^{y},y(0)=C",
    ] {
        for style in BOTH {
            let solved = offers(problem, style).and_then(|all| solve(problem, &all[0], style).map(|_| ()));
            assert!(solved.is_err(), "{problem} {style:?}");
        }
    }
}
