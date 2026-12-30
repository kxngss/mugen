//! Matrices and vectors: sums, products, determinants, inverses, rows, eigenvalues, and equations.

use super::*;

const TWO: &str = r"\begin{pmatrix}1&2\\3&4\end{pmatrix}";
const THREE: &str = r"\begin{pmatrix}2&1&0\\1&3&-1\\0&2&4\end{pmatrix}";

fn solved(problem: &str, task: &Task, style: Style) -> String {
    let solution = solve(problem, task, style).unwrap_or_else(|why| panic!("{problem}: {why}"));
    solution.answer.unwrap().tex
}

fn steps(problem: &str, task: &Task, style: Style) -> Vec<String> {
    solve(problem, task, style).unwrap().steps.into_iter().map(|step| step.after.tex).collect()
}

#[test]
fn terms_with_matrices_are_worked_out() {
    for (problem, wanted) in [
        (format!(r"{TWO}+\begin{{bmatrix}}5&6\\7&8\end{{bmatrix}}"), r"\begin{pmatrix}6&8\\10&12\end{pmatrix}"),
        (format!(r"{TWO}\begin{{pmatrix}}0&1\\1&0\end{{pmatrix}}"), r"\begin{pmatrix}2&1\\4&3\end{pmatrix}"),
        (format!(r"\begin{{pmatrix}}0&1\\1&0\end{{pmatrix}}\cdot {TWO}"), r"\begin{pmatrix}3&4\\1&2\end{pmatrix}"),
        (format!(r"2{TWO}^T-{TWO}"), r"\begin{pmatrix}1&4\\1&4\end{pmatrix}"),
        (r"\begin{pmatrix}1&1\\0&1\end{pmatrix}^5".into(), r"\begin{pmatrix}1&5\\0&1\end{pmatrix}"),
        (format!(r"{TWO}^{{-1}}\begin{{pmatrix}}5\\6\end{{pmatrix}}"), r"\begin{pmatrix}-4\\\frac{9}{2}\end{pmatrix}"),
        (r"\begin{pmatrix}1\\2\\3\end{pmatrix}\cdot\begin{pmatrix}4\\5\\6\end{pmatrix}".into(), "32"),
        (r"\begin{pmatrix}1\\2\\3\end{pmatrix}\times\begin{pmatrix}4\\5\\6\end{pmatrix}".into(), r"\begin{pmatrix}-3\\6\\-3\end{pmatrix}"),
        (r"\begin{pmatrix}1&2\end{pmatrix}\begin{pmatrix}3\\4\end{pmatrix}".into(), "11"),
        (r"\left|\begin{pmatrix}3\\4\end{pmatrix}\right|".into(), "5"),
        (r"\begin{vmatrix}a&b\\c&d\end{vmatrix}".into(), "ad-bc"),
        (r"\det\left(\begin{array}{cc}1&2\\3&4\end{array}\right)".into(), "-2"),
        (r"\begin{vmatrix}1&2&0&1\\3&4&1&0\\0&1&2&1\\1&0&0&2\end{vmatrix}".into(), "-19"),
    ] {
        for style in BOTH {
            assert_eq!(answer(&problem, style), wanted, "{problem} {style:?}");
            drawn(&problem, style);
        }
    }
}

#[test]
fn a_matrix_has_a_determinant_and_an_inverse() {
    for style in BOTH {
        assert_eq!(solved(THREE, &Task::Determinant, style), "24");
        assert_eq!(solved(TWO, &Task::Inverse, style), r"\begin{pmatrix}-2&1\\\frac{3}{2}&-\frac{1}{2}\end{pmatrix}");
        assert_eq!(solved(&format!("A={TWO}"), &Task::Determinant, style), "-2");
        solved(THREE, &Task::Inverse, style);
        let general = r"\begin{pmatrix}a&b\\c&d\end{pmatrix}";
        let inverse = solve(general, &Task::Inverse, style).unwrap();
        assert!(inverse.note.unwrap().contains("ad-bc"));
        // Its rows say the same thing twice.
        for flat in [
            r"\begin{pmatrix}1&2\\2&4\end{pmatrix}",
            r"\begin{pmatrix}1&2&3\\4&5&6\\7&8&9\end{pmatrix}",
        ] {
            let solution = solve(flat, &Task::Inverse, style).unwrap();
            assert!(solution.answer.is_none());
            assert!(solution.note.unwrap().contains("no inverse"));
            assert_eq!(solved(flat, &Task::Determinant, style), "0");
        }
        drawn(TWO, style);
        drawn(THREE, style);
    }
}

#[test]
fn the_methods_for_matrices_are_those_of_the_style() {
    let first = |style| steps(THREE, &Task::Determinant, style)[1].clone();
    assert!(first(Style::European).starts_with(r"2\cdot 3\cdot 4"));
    assert!(first(Style::American).starts_with(r"2\begin{vmatrix}3&-1\\2&4\end{vmatrix}"));
    let first = |style| steps(TWO, &Task::Inverse, style)[0].clone();
    assert!(first(Style::European).contains("{cc|cc}"));
    assert!(first(Style::American).starts_with(r"\frac{1}{1\cdot 4-2\cdot 3}"));
}

#[test]
fn rows_are_brought_down_to_steps() {
    let system = r"\left(\begin{array}{cc|c}1&2&3\\4&5&6\end{array}\right)";
    for style in BOTH {
        assert_eq!(
            solved(system, &Task::Reduce, style),
            r"\left(\begin{array}{cc|c}1&0&-1\\0&1&2\end{array}\right)"
        );
        assert_eq!(
            solved(r"\begin{pmatrix}1&2&3\\2&4&6\end{pmatrix}", &Task::Reduce, style),
            r"\begin{pmatrix}1&2&3\\0&0&0\end{pmatrix}"
        );
        drawn(system, style);
    }
}

#[test]
fn eigenvalues_come_with_their_vectors() {
    let american = |problem: &str| solved(problem, &Task::Eigen, Style::American).replace(r",\quad ", " ");
    assert_eq!(
        american(r"\begin{pmatrix}4&1\\2&3\end{pmatrix}"),
        r"\lambda_{1}=5 v_{1}=\begin{pmatrix}1\\1\end{pmatrix} \lambda_{2}=2 v_{2}=\begin{pmatrix}-1\\2\end{pmatrix}"
    );
    // One value with two directions.
    assert_eq!(
        american(r"\begin{pmatrix}2&0\\0&2\end{pmatrix}"),
        r"\lambda_{1}=2 v_{1}=\begin{pmatrix}1\\0\end{pmatrix} v_{2}=\begin{pmatrix}0\\1\end{pmatrix}"
    );
    for style in BOTH {
        for problem in [
            r"\begin{pmatrix}1&2\\1&1\end{pmatrix}",
            r"\begin{pmatrix}1&1\\0&1\end{pmatrix}",
            r"\begin{pmatrix}2&0&0\\0&3&4\\0&4&9\end{pmatrix}",
            r"\begin{pmatrix}1&2&0\\1&1&0\\0&0&3\end{pmatrix}",
        ] {
            assert!(solved(problem, &Task::Eigen, style).contains(r"\lambda_{1}="), "{problem}");
            drawn(problem, style);
        }
        let turn = solve(r"\begin{pmatrix}0&-1\\1&0\end{pmatrix}", &Task::Eigen, style).unwrap();
        assert!(turn.answer.is_none());
        let turn = r"\begin{pmatrix}0&-1&0\\1&0&0\\0&0&1\end{pmatrix}";
        assert!(solve(turn, &Task::Eigen, style).unwrap().note.unwrap().contains("not real"));
    }
}

#[test]
fn equations_of_matrices_are_systems() {
    for style in BOTH {
        for (problem, wanted) in [
            (
                r"\begin{pmatrix}2&1\\1&3\end{pmatrix}\begin{pmatrix}x\\y\end{pmatrix}=\begin{pmatrix}4\\7\end{pmatrix}",
                r"\begin{cases}x=1\\y=2\end{cases}",
            ),
            (
                r"x\begin{pmatrix}1\\2\end{pmatrix}+y\begin{pmatrix}3\\4\end{pmatrix}=\begin{pmatrix}5\\6\end{pmatrix}",
                r"\begin{cases}x=-1\\y=2\end{cases}",
            ),
        ] {
            assert_eq!(answer(problem, style), wanted, "{problem}");
            drawn(problem, style);
        }
        let never = r"\begin{pmatrix}1&1\\1&1\end{pmatrix}\begin{pmatrix}x\\y\end{pmatrix}=\begin{pmatrix}1\\2\end{pmatrix}";
        assert!(first(never, style).unwrap().answer.is_none());
    }
}

#[test]
fn what_does_not_fit_together_is_refused() {
    for style in BOTH {
        for problem in [
            r"\begin{pmatrix}1&2\\3&4\end{pmatrix}+\begin{pmatrix}5\\7\end{pmatrix}",
            r"\begin{pmatrix}1\\2\end{pmatrix}\begin{pmatrix}5\\7\end{pmatrix}",
            r"\begin{pmatrix}1&2\\3&4\end{pmatrix}+1",
            r"\begin{pmatrix}1&2\\2&4\end{pmatrix}^{-1}\begin{pmatrix}5\\6\end{pmatrix}",
            r"\begin{pmatrix}1\\2\end{pmatrix}\times\begin{pmatrix}5\\7\end{pmatrix}",
            r"\begin{pmatrix}1&2\\3\end{pmatrix}",
            r"\begin{matrix}1&2\\3&4\end{matrix}",
            r"\frac{1}{\begin{pmatrix}1&2\\3&4\end{pmatrix}}",
            r"\frac{d}{dx}\begin{pmatrix}x&2\\3&4\end{pmatrix}",
            r"\begin{pmatrix}1&2\\3&4",
        ] {
            let why = first(problem, style).err();
            assert!(why.is_some_and(|why| !why.is_empty()), "{problem} {style:?}");
        }
    }
}
