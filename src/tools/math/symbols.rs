//! What can be put into the LaTeX with one press: templates with gaps to fill, letters and signs.

/// Its name, the LaTeX, and what it is shown as if that is not the same. The caret goes to `•`,
/// where what was selected ends up.
pub type Sign = (&'static str, &'static str, &'static str);

/// Where the caret goes.
pub const GAP: char = '•';

pub const TABS: [(&str, &[Sign]); 7] = [
    (
        "Basics",
        &[
            ("Fraction", r"\frac{•}{}", r"\frac{a}{b}"),
            ("Power", "^{•}", "x^{n}"),
            ("Index", "_{•}", "x_{i}"),
            ("Index and power", "_{•}^{}", "x_{i}^{n}"),
            ("Square root", r"\sqrt{•}", r"\sqrt{x}"),
            ("Root", r"\sqrt[]{•}", r"\sqrt[n]{x}"),
            ("Sum", r"\sum_{•}^{}", r"\sum_{i}^{n}"),
            ("Product", r"\prod_{•}^{}", r"\prod_{i}^{n}"),
            ("Integral", r"\int_{•}^{}", r"\int_{a}^{b}"),
            ("Double integral", r"\iint_{•}", r"\iint_{D}"),
            ("Closed integral", r"\oint_{•}", r"\oint_{C}"),
            ("Limit", r"\lim_{• \to }", r"\lim_{x\to a}"),
            ("Derivative", r"\frac{d•}{dx}", r"\frac{dy}{dx}"),
            (
                "Partial derivative",
                r"\frac{\partial •}{\partial x}",
                r"\frac{\partial f}{\partial x}",
            ),
            ("Binomial", r"\binom{•}{}", r"\binom{n}{k}"),
            ("Round brackets", r"\left( • \right)", r"\left( x \right)"),
            ("Square brackets", r"\left[ • \right]", r"\left[ x \right]"),
            (
                "Curly brackets",
                r"\left\{ • \right\}",
                r"\left\{ x \right\}",
            ),
            ("Absolute value", r"\left| • \right|", r"\left| x \right|"),
            ("Length", r"\left\| • \right\|", r"\left\| x \right\|"),
            (
                "Matrix in round brackets",
                "\\begin{pmatrix}\n• &  \\\\\n  &  \n\\end{pmatrix}",
                r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}",
            ),
            (
                "Matrix in square brackets",
                "\\begin{bmatrix}\n• &  \\\\\n  &  \n\\end{bmatrix}",
                r"\begin{bmatrix} a & b \\ c & d \end{bmatrix}",
            ),
            (
                "Determinant",
                "\\begin{vmatrix}\n• &  \\\\\n  &  \n\\end{vmatrix}",
                r"\begin{vmatrix} a & b \\ c & d \end{vmatrix}",
            ),
            (
                "Cases",
                "\\begin{cases}\n• & \\text{if }  \\\\\n  & \\text{otherwise}\n\\end{cases}",
                r"\begin{cases} a \\ b \end{cases}",
            ),
            (
                "Aligned equations",
                "\\begin{aligned}\n• &=  \\\\\n  &=  \n\\end{aligned}",
                r"\begin{aligned} a &= b \\ &= c \end{aligned}",
            ),
            ("Words", r"\text{•}", r"\text{abc}"),
        ],
    ),
    (
        "Greek",
        &[
            ("alpha", r"\alpha", ""),
            ("beta", r"\beta", ""),
            ("gamma", r"\gamma", ""),
            ("delta", r"\delta", ""),
            ("epsilon", r"\epsilon", ""),
            ("round epsilon", r"\varepsilon", ""),
            ("zeta", r"\zeta", ""),
            ("eta", r"\eta", ""),
            ("theta", r"\theta", ""),
            ("round theta", r"\vartheta", ""),
            ("iota", r"\iota", ""),
            ("kappa", r"\kappa", ""),
            ("lambda", r"\lambda", ""),
            ("mu", r"\mu", ""),
            ("nu", r"\nu", ""),
            ("xi", r"\xi", ""),
            ("pi", r"\pi", ""),
            ("rho", r"\rho", ""),
            ("sigma", r"\sigma", ""),
            ("tau", r"\tau", ""),
            ("upsilon", r"\upsilon", ""),
            ("phi", r"\phi", ""),
            ("round phi", r"\varphi", ""),
            ("chi", r"\chi", ""),
            ("psi", r"\psi", ""),
            ("omega", r"\omega", ""),
            ("capital Gamma", r"\Gamma", ""),
            ("capital Delta", r"\Delta", ""),
            ("capital Theta", r"\Theta", ""),
            ("capital Lambda", r"\Lambda", ""),
            ("capital Xi", r"\Xi", ""),
            ("capital Pi", r"\Pi", ""),
            ("capital Sigma", r"\Sigma", ""),
            ("capital Upsilon", r"\Upsilon", ""),
            ("capital Phi", r"\Phi", ""),
            ("capital Psi", r"\Psi", ""),
            ("capital Omega", r"\Omega", ""),
        ],
    ),
    (
        "Signs",
        &[
            ("plus or minus", r"\pm", ""),
            ("minus or plus", r"\mp", ""),
            ("times", r"\times", ""),
            ("dot", r"\cdot", ""),
            ("divided by", r"\div", ""),
            ("not equal", r"\neq", ""),
            ("about equal", r"\approx", ""),
            ("identical", r"\equiv", ""),
            ("similar", r"\sim", ""),
            ("congruent", r"\cong", ""),
            ("at most", r"\leq", ""),
            ("at least", r"\geq", ""),
            ("much less", r"\ll", ""),
            ("much greater", r"\gg", ""),
            ("proportional", r"\propto", ""),
            ("infinity", r"\infty", ""),
            ("partial", r"\partial", ""),
            ("nabla", r"\nabla", ""),
            ("circle", r"\circ", ""),
            ("degrees", r"^{\circ}", r"x^{\circ}"),
            ("prime", r"^{\prime}", r"x^{\prime}"),
            ("circled plus", r"\oplus", ""),
            ("circled times", r"\otimes", ""),
            ("angle", r"\angle", ""),
            ("perpendicular", r"\perp", ""),
            ("parallel", r"\parallel", ""),
            ("divides", r"\mid", ""),
            ("dots", r"\dots", ""),
            ("dots in the middle", r"\cdots", ""),
            ("dots down", r"\vdots", ""),
            ("dots across", r"\ddots", ""),
            ("h bar", r"\hbar", ""),
            ("script l", r"\ell", ""),
            ("real part", r"\Re", ""),
            ("imaginary part", r"\Im", ""),
        ],
    ),
    (
        "Sets",
        &[
            ("in", r"\in", ""),
            ("not in", r"\notin", ""),
            ("contains", r"\ni", ""),
            ("subset", r"\subset", ""),
            ("subset or equal", r"\subseteq", ""),
            ("superset", r"\supset", ""),
            ("superset or equal", r"\supseteq", ""),
            ("union", r"\cup", ""),
            ("intersection", r"\cap", ""),
            ("without", r"\setminus", ""),
            ("empty set", r"\emptyset", ""),
            ("natural numbers", r"\mathbb{N}", ""),
            ("integers", r"\mathbb{Z}", ""),
            ("rational numbers", r"\mathbb{Q}", ""),
            ("real numbers", r"\mathbb{R}", ""),
            ("complex numbers", r"\mathbb{C}", ""),
            ("for all", r"\forall", ""),
            ("there is", r"\exists", ""),
            ("there is no", r"\nexists", ""),
            ("not", r"\neg", ""),
            ("and", r"\land", ""),
            ("or", r"\lor", ""),
            ("therefore", r"\therefore", ""),
            ("because", r"\because", ""),
            ("big union", r"\bigcup_{•}", r"\bigcup_{i}"),
            ("big intersection", r"\bigcap_{•}", r"\bigcap_{i}"),
        ],
    ),
    (
        "Arrows",
        &[
            ("right", r"\to", ""),
            ("left", r"\leftarrow", ""),
            ("both ways", r"\leftrightarrow", ""),
            ("follows", r"\Rightarrow", ""),
            ("follows from", r"\Leftarrow", ""),
            ("equivalent", r"\Leftrightarrow", ""),
            ("maps to", r"\mapsto", ""),
            ("long right", r"\longrightarrow", ""),
            ("up", r"\uparrow", ""),
            ("down", r"\downarrow", ""),
            ("up right", r"\nearrow", ""),
            ("down right", r"\searrow", ""),
            ("hooked right", r"\hookrightarrow", ""),
            ("balance", r"\rightleftharpoons", ""),
            ("right with words", r"\xrightarrow{•}", r"\xrightarrow{abc}"),
        ],
    ),
    (
        "Accents",
        &[
            ("hat", r"\hat{•}", r"\hat{x}"),
            ("bar", r"\bar{•}", r"\bar{x}"),
            ("vector", r"\vec{•}", r"\vec{x}"),
            ("tilde", r"\tilde{•}", r"\tilde{x}"),
            ("dot over it", r"\dot{•}", r"\dot{x}"),
            ("two dots over it", r"\ddot{•}", r"\ddot{x}"),
            ("line over it", r"\overline{•}", r"\overline{ab}"),
            ("line under it", r"\underline{•}", r"\underline{ab}"),
            ("wide hat", r"\widehat{•}", r"\widehat{ab}"),
            (
                "arrow over it",
                r"\overrightarrow{•}",
                r"\overrightarrow{ab}",
            ),
            ("brace over it", r"\overbrace{•}^{}", r"\overbrace{ab}^{n}"),
            (
                "brace under it",
                r"\underbrace{•}_{}",
                r"\underbrace{ab}_{n}",
            ),
            ("crossed out", r"\cancel{•}", r"\cancel{x}"),
            ("box around it", r"\boxed{•}", r"\boxed{x}"),
        ],
    ),
    (
        "Letters",
        &[
            ("bold", r"\mathbf{•}", r"\mathbf{Ab}"),
            ("upright", r"\mathrm{•}", r"\mathrm{Ab}"),
            ("double-struck", r"\mathbb{•}", r"\mathbb{AB}"),
            ("calligraphic", r"\mathcal{•}", r"\mathcal{AB}"),
            ("script", r"\mathscr{•}", r"\mathscr{AB}"),
            ("blackletter", r"\mathfrak{•}", r"\mathfrak{Ab}"),
            ("sans serif", r"\mathsf{•}", r"\mathsf{Ab}"),
            ("typewriter", r"\mathtt{•}", r"\mathtt{Ab}"),
            ("sine", r"\sin", ""),
            ("cosine", r"\cos", ""),
            ("tangent", r"\tan", ""),
            ("logarithm", r"\log", ""),
            ("natural logarithm", r"\ln", ""),
            ("exponential", r"\exp", ""),
            ("maximum", r"\max", ""),
            ("minimum", r"\min", ""),
            ("determinant", r"\det", ""),
        ],
    ),
];

/// The LaTeX it is shown as.
pub fn sample(&(_, piece, sample): &Sign) -> &'static str {
    if sample.is_empty() { piece } else { sample }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::math::{Look, set};
    use std::collections::HashSet;

    #[test]
    fn everything_there_is_to_insert_can_be_set() {
        for (tab, signs) in TABS {
            let mut names = HashSet::new();
            for sign in signs {
                let (name, piece, _) = sign;
                assert!(names.insert(name), "{name} is twice in {tab}");
                assert!(piece.matches(GAP).count() <= 1, "{name}");
                let whole = format!("x{}", piece.replace(GAP, "x"));
                for source in [sample(sign), &whole] {
                    let set = set(source, &[], &Look::default());
                    assert!(set.is_ok(), "{name}: {source}");
                }
            }
        }
    }
}
