//! Numbers with an imaginary part, and equations solved with them.

use super::*;

fn solved(problem: &str, task: &Task, style: Style) -> String {
    drawn(problem, style);
    let solution = solve(problem, task, style).unwrap_or_else(|why| panic!("{problem}: {why}"));
    solution.answer.unwrap().tex
}

#[test]
fn numbers_with_an_imaginary_part_are_worked_out() {
    for (problem, wanted) in [
        ("(2+3i)(1-i)", "5+i"),
        ("(1+i)^{10}", "32i"),
        ("i^7", "-i"),
        (r"\frac{1}{i}", "-i"),
        (r"\frac{2+3i}{1-i}", r"-\frac{1}{2}+\frac{5i}{2}"),
        ("|3+4i|", "5"),
        (r"\overline{2+3i}", "2-3i"),
        (r"(2+3i)\cdot\overline{2+3i}", "13"),
        (r"e^{i\pi}", "-1"),
        (r"2e^{i\frac{\pi}{3}}", r"1+\sqrt{3}\cdot i"),
        (r"3+2i+\sqrt{-4}", "3+4i"),
    ] {
        for style in BOTH {
            assert_eq!(solved(problem, &Task::Complex, style), wanted, "{problem} {style:?}");
        }
    }
    // Over other things a bar can mean an average or an opposite.
    assert!(first(r"\overline{x}=5", Style::European).is_err());
}

#[test]
fn a_number_has_a_size_and_an_angle() {
    let polar = |problem| solved(problem, &Task::Polar, Style::European);
    assert_eq!(polar("1+i"), r"\sqrt{2}\cdot e^{\frac{\pi i}{4}}");
    assert_eq!(polar("-2-2i"), r"2\sqrt{2}\cdot e^{-\frac{3\pi i}{4}}");
    assert_eq!(
        solved("1+i", &Task::Polar, Style::American),
        r"\sqrt{2}\left(\cos\left(\frac{\pi}{4}\right)+i\sin\left(\frac{\pi}{4}\right)\right)"
    );
    // Nothing has no angle.
    assert!(solve("i-i", &Task::Polar, Style::American).is_err());
}

#[test]
fn equations_have_as_many_answers_as_their_highest_power() {
    let x = Task::Roots("x".into());
    let z = Task::Roots("z".into());
    for (problem, task, wanted) in [
        ("x^2=-4", &x, "x=2i or x=-2i"),
        ("x^2+2x+5=0", &x, "x=-1+2i or x=-1-2i"),
        ("x^3-x^2+x-1=0", &x, "x=1 or x=i or x=-i"),
        ("x^4+5x^2+4=0", &x, "x=i or x=-i or x=2i or x=-2i"),
        ("x^4=1", &x, "x=1 or x=i or x=-1 or x=-i"),
        ("z^2=3+4i", &z, "z=2+i or z=-2-i"),
        ("(1+i)z=2", &z, "z=1-i"),
        ("z^2-(3+i)z+2+i=0", &z, "z=2+i or z=1"),
    ] {
        let found = solved(problem, task, Style::American).replace(r"\text{ or }", " or ");
        assert_eq!(found, wanted, "{problem}");
        solved(problem, task, Style::European);
    }
    for problem in ["x^5=1", "x^4=-4", "2x^2-3x+5=0", "x^3=8", "x^4+x^3+x^2+x=0"] {
        for style in BOTH {
            solved(problem, &x, style);
        }
    }
}

#[test]
fn without_being_asked_only_real_answers_count() {
    for style in BOTH {
        let solution = first("x^2=-4", style).unwrap();
        assert!(solution.answer.is_none());
        assert!(solution.note.unwrap().contains("No real solution"));
        // All answers are real, so there is nothing more to find.
        let offered = offers("x^2-4=0", style).unwrap();
        assert!(!offered.contains(&Task::Roots("x".into())));
    }
}
