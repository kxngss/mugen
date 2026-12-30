//! Asks SymPy, a math engine written in Python, where the rules here lead to no exact answer. It is
//! downloaded when somebody wants it, and runs in a process of its own that has only so much time.
//!
//! What it is asked is written from a formula that was read, never copied from its LaTeX, as a board
//! may come from anybody. What it answers is checked like every other answer.

use super::equation::answers;
use super::node::Kind::*;
use super::node::{Joint, Node, Q, Side, Sign};
use super::write::decimal;
use super::{Change, End, Story, Style, Task, check, mixed, near, slope};
use crate::app::model_download::{Model, Part};
use crate::file::{Coming, apart};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Whether there is a Python for this kind of computer.
pub const WORKS: bool = cfg!(all(windows, target_arch = "x86_64"));

/// Python by the Python Software Foundation, SymPy and mpmath by their authors.
pub static ENGINE: Model = Model::new(
    ["math engine", "sympy 1.14"],
    &[
        Part {
            from: "https://www.python.org/ftp/python/3.13.12/",
            name: "python-3.13.12-embed-amd64.zip",
            size: 10_941_233,
            sum: "76f238f606250c87c6beac75dccd35ee99070a13490555936abb6cb64ecce3d0",
        },
        Part {
            from: "https://files.pythonhosted.org/packages/a2/09/77d55d46fd61b4a135c444fc97158ef34a095e5681d0a6c10b75bf356191/",
            name: "sympy-1.14.0-py3-none-any.whl",
            size: 6_299_353,
            sum: "e091cc3e99d2141a0ba2847328f5479b05d94a6635cb96148ccb3f34671bd8f5",
        },
        Part {
            from: "https://files.pythonhosted.org/packages/43/e3/7d92a15f894aa0c9c4b49b8ee9ac9850d6e63b03c9c32c0367a13ae62209/",
            name: "mpmath-1.3.0-py3-none-any.whl",
            size: 536_198,
            sum: "a0b2b9fe80bbcd81a6647ff13108738cfb482d481d826cc0e02f5b35e5c88d2c",
        },
    ],
);

/// What Python runs.
const SCRIPT: &str = include_str!("symbolic.py");
/// Seconds for one question, and for the first one, which prepares all of SymPy.
const PATIENCE: u64 = 10;
const FIRST: u64 = 180;
/// An answer with more parts than this helps nobody.
const LARGEST: usize = 70;
/// How far from zero it is made sure that no answer is missing.
const REACH: f64 = 100.0;

/// The folder it is unpacked to, which only has its name once everything in it works.
fn home() -> Option<PathBuf> {
    // The one that tests use is named by whoever starts them.
    #[cfg(test)]
    return std::env::var_os("MUGEN_MATH_ENGINE").map(PathBuf::from);
    #[cfg(not(test))]
    ENGINE.folder().map(|folder| folder.join("engine"))
}

pub fn here() -> bool {
    WORKS && home().is_some_and(|home| home.join("python.exe").is_file())
}

/// Downloads and unpacks it on another thread, until `stop` is set.
pub fn fetch(stop: Arc<AtomicBool>) -> Coming<Result<(), String>> {
    apart(move || {
        ENGINE.get(&stop)?;
        let folder = ENGINE.folder().ok_or(tr!("fetch.there_is_no_folder_to_keep_it"))?;
        unpack(&folder).ok_or_else(|| tr!("engine.it_could_not_be_unpacked").into())
    })
}

/// A program that opens no window.
fn quiet(program: &Path) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn unpack(folder: &Path) -> Option<()> {
    let (way, home) = (folder.join("engine.new"), folder.join("engine"));
    for old in [&way, &home] {
        if old.exists() {
            std::fs::remove_dir_all(old).ok()?;
        }
    }
    std::fs::create_dir_all(&way).ok()?;
    // Every Windows since 2018 has it, and it reads zip files.
    let tar = PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\tar.exe");
    for part in ENGINE.parts() {
        let done = quiet(&tar)
            .arg("-xf")
            .arg(folder.join(part.name))
            .arg("-C")
            .arg(&way)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !done.ok()?.success() {
            return None;
        }
    }
    let question = json!({
        "task": "value", "parts": ["Integer(1)"], "letters": 0, "by": null, "seconds": FIRST,
    });
    run(&way, &question.to_string(), FIRST)?.get("value")?;
    std::fs::rename(way, home).ok()
}

/// Has one question answered. It ends after so many seconds, whatever it is doing.
fn run(home: &Path, question: &str, seconds: u64) -> Option<Value> {
    let mut child = quiet(&home.join("python.exe"))
        .args(["-c", SCRIPT])
        .current_dir(home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let (send, said) = channel();
    if let (Some(mut into), Some(out)) = (child.stdin.take(), child.stdout.take()) {
        let question = format!("{question}\n");
        std::thread::spawn(move || {
            let _ = into.write_all(question.as_bytes());
            drop(into);
            let mut words = String::new();
            let _ = out.take(1 << 20).read_to_string(&mut words);
            let _ = send.send(words);
        });
    }
    let words = said.recv_timeout(Duration::from_secs(seconds + 2));
    let _ = child.kill();
    let _ = child.wait();
    serde_json::from_str(words.ok()?.trim()).ok()
}

/// The answer to a question. The last one is kept, as the menu asks before the player does.
fn ask(question: &Value) -> Option<Value> {
    static LAST: Mutex<Option<(String, Option<Value>)>> = Mutex::new(None);
    let question = question.to_string();
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((own, answer)) = &*last
        && *own == question
    {
        return answer.clone();
    }
    let answer = run(&home()?, &question, PATIENCE);
    *last = Some((question, answer.clone()));
    answer
}

/// Every letter in a formula, those it can be solved for first.
fn names(node: &Node) -> Vec<String> {
    fn gather(node: &Node, all: &mut Vec<String>) {
        let own = match &node.kind {
            Var(name) | Slope(_, name, _) | Area(_, name, _) => Some(name),
            Sum(_, name, _) | Limit(_, name, ..) => Some(name),
            _ => None,
        };
        if let Some(own) = own.filter(|own| !all.contains(own)) {
            all.push(own.clone());
        }
        node.parts().into_iter().for_each(|part| gather(part, all));
    }
    let mut all = node.letters();
    gather(node, &mut all);
    all
}

/// A formula in Python. Letters are only numbered, so nothing in here is anybody's own words.
fn code(node: &Node, names: &[String]) -> Option<String> {
    let go = |node: &Node| code(node, names);
    let letter = |name: &String| Some(format!("v[{}]", names.iter().position(|own| own == name)?));
    let joined = |all: &[Node], by: &str| {
        let all: Option<Vec<String>> = all.iter().map(go).collect();
        Some(format!("({})", all?.join(by)))
    };
    Some(match &node.kind {
        Num(q) => format!("Rational({},{})", q.top, q.low),
        Var(name) => letter(name)?,
        Fixed("e", _) => "E".into(),
        Fixed(r"\pi", _) => "pi".into(),
        Fixed(r"\infty", _) => "oo".into(),
        Add(all) => joined(all, "+")?,
        Mul(all) => joined(all, "*")?,
        Neg(a) => format!("(-{})", go(a)?),
        Div(a, b) | Ratio(a, b) => format!("({}/{})", go(a)?, go(b)?),
        Pow(a, b) => format!("({}**{})", go(a)?, go(b)?),
        Root(a, index) => format!("({}**Rational(1,{index}))", go(a)?),
        Log(base, a) => format!("log({},{})", go(a)?, go(base)?),
        Call("log", a) => format!("log({},10)", go(a)?),
        Choose(a, b) => format!("binomial({},{})", go(a)?, go(b)?),
        Call(name, a) => {
            let name = match *name {
                "fact" => "factorial",
                "ln" => "log",
                "abs" => "Abs",
                "conj" => "conjugate",
                "arcsin" => "asin",
                "arccos" => "acos",
                "arctan" => "atan",
                "arccot" => return Some(format!("(pi/2-atan({}))", go(a)?)),
                "sin" | "cos" | "tan" | "cot" | "sec" | "csc" | "sinh" | "cosh" | "tanh" | "exp" => {
                    name
                }
                _ => return None,
            };
            format!("{name}({})", go(a)?)
        }
        Slope(a, name, _) => format!("Derivative({},{})", go(a)?, letter(name)?),
        Area(a, name, None) => format!("Integral({},{})", go(a)?, letter(name)?),
        Area(a, name, Some(ends)) | Sum(a, name, ends) => {
            let what = if matches!(node.kind, Sum(..)) { "Sum" } else { "Integral" };
            let [low, high] = [go(&ends[0])?, go(&ends[1])?];
            format!("{what}({},({},{low},{high}))", go(a)?, letter(name)?)
        }
        Limit(a, name, to, side) => {
            let way = match side {
                Side::Both if to.value(&|_| Some(0.0)).is_some_and(f64::is_infinite) => "+",
                Side::Both => "+-",
                Side::Above => "+",
                Side::Below => "-",
            };
            format!("Limit({},{},{},'{way}')", go(a)?, letter(name)?, go(to)?)
        }
        _ => return None,
    })
}

/// What the script calls a function, which is what it is called here.
const CALLS: [&str; 14] = [
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh",
    "ln", "abs",
];

/// A tree of the script as a formula. `turn` is the letter for any whole number.
fn formula(tree: &Value, names: &[String], turn: &str) -> Option<Node> {
    let [what, parts @ ..] = &tree.as_array()?[..] else {
        return None;
    };
    let go = |part: &Value| formula(part, names, turn);
    let all = || parts.iter().map(go).collect::<Option<Vec<Node>>>();
    let one = |i: usize| go(parts.get(i)?).map(Box::new);
    Some(match what.as_str()? {
        "num" => Node::number(Q::new(parts.first()?.as_str()?.parse().ok()?, 1)?, false),
        "var" => Node::var(names.get(usize::try_from(parts.first()?.as_u64()?).ok()?)?),
        "k" => Node::var(turn),
        "e" => Node::new(Fixed("e", std::f64::consts::E)),
        "pi" => Node::new(Fixed(r"\pi", std::f64::consts::PI)),
        "add" => Node::sum(all()?),
        "mul" => Node::product(all()?),
        "neg" => one(0)?.minus(),
        "div" => Node::new(Div(one(0)?, one(1)?)),
        "pow" => Node::new(Pow(one(0)?, one(1)?)),
        "root" => {
            let index = u32::try_from(parts.get(1)?.as_u64()?).ok()?;
            Node::new(Root(one(0)?, index))
        }
        "call" => {
            let name = parts.first()?.as_str()?;
            let name = CALLS.into_iter().find(|own| *own == name)?;
            Node::new(Call(name, one(1)?))
        }
        _ => return None,
    })
}

/// Logarithms of what can be below zero get an absolute value, as an integral has them.
fn sized(node: &Node, name: &str) -> Node {
    if let Call("ln", inside) = &node.kind {
        let below = |i: i32| {
            let value = inside.value(&|own| Some(if own == name { f64::from(i) + 0.3 } else { 1.7 }));
            value.is_some_and(|value| value < 0.0)
        };
        if (-12..12).any(below) {
            return Node::new(Call("ln", Box::new(Node::new(Call("abs", inside.clone())))));
        }
    }
    node.with(&mut |part| sized(part, name))
}

/// What numbers are about, for those that do not show it.
fn about(values: &[Node], style: Style) -> Option<String> {
    let all = values.iter().filter(|value| value.plain().is_none());
    let all = all.map(|value| {
        let near = value.value(&|_| None)?;
        let near = Q::new((near * 10_000.0).round() as i128, 10_000)?;
        Some(format!("${}$", decimal(near, style)))
    });
    let all = all.collect::<Option<Vec<_>>>()?;
    (!all.is_empty()).then(|| tr!("solve.clear.that_is_about", answers = all.join(", ")))
}

/// Works a problem out, or gives nothing if that does not lead to an answer that fits.
pub(super) fn solve(problem: &Node, task: &Task, style: Style) -> Option<(Story, End)> {
    if !here() || mixed::is_imaginary(problem) {
        return None;
    }
    let names = names(problem);
    let turn = |name: &str| if name == "k" { "n" } else { "k" };
    let question = |task: &str, parts: Vec<String>, by: Option<usize>| {
        ask(&json!({
            "task": task, "parts": parts, "letters": names.len(), "by": by, "seconds": PATIENCE,
        }))
    };
    let whole = || code(problem, &names);
    let (after, end) = match task {
        Task::Solve(name) => {
            let (Sign::Equal, left, right) = problem.sides()? else {
                return None;
            };
            let parts = vec![code(left, &names)?, code(right, &names)?];
            let said = question("solve", parts, names.iter().position(|own| own == name))?;
            let alone = problem.letters() == [name.as_str()];
            let reach = if mixed::is_large(problem) { near::LARGE_REACH } else { REACH };
            if said.get("never").is_some() {
                // It is only believed where trying numbers says the same.
                let odd = problem.any(&|node| matches!(node.kind, Root(_, index) if index % 2 == 1));
                if odd || !alone || !near::roots(problem, name, reach, 1)?.is_empty() {
                    return None;
                }
                (problem.clone(), End::Never(tr!("solve.symbolic.no_solution", reach = reach)))
            } else {
                let turn = turn(name);
                let values = said.get("values")?.as_array()?.iter();
                let values = values.map(|tree| formula(tree, &names, turn));
                let values = values.collect::<Option<Vec<Node>>>()?;
                if values.is_empty() {
                    return None;
                }
                let turns = values.iter().any(|value| value.has(turn)) && !problem.has(turn);
                if alone && !turns {
                    let seen = near::roots(problem, name, reach, 50)?;
                    let there = |x: &f64| {
                        let mut all = values.iter().filter_map(|value| value.value(&|_| None));
                        all.any(|own| (own - x).abs() < 1e-3)
                    };
                    if !seen.iter().all(there) {
                        return None;
                    }
                }
                let sure = said.get("all").and_then(Value::as_bool) == Some(true);
                let mut notes = Vec::new();
                if turns {
                    notes.push(tr!("solve.waves.any_whole_number", letter = turn));
                } else if alone {
                    notes.extend(about(&values, style));
                }
                if !sure {
                    notes.push(tr!("solve.symbolic.there_may_be_more").into());
                }
                let note = (!notes.is_empty()).then(|| notes.join(" "));
                (answers(name, values, style), End::Done(note))
            }
        }
        Task::Both | Task::System => {
            let List(joint, lines) = &problem.kind else {
                return None;
            };
            let mut parts = Vec::new();
            for line in lines {
                let (_, left, right) = line.sides()?;
                parts.extend([code(left, &names)?, code(right, &names)?]);
            }
            let said = question("system", parts, None)?;
            let points = said.get("points")?.as_array()?;
            let many = points.len() > 1;
            let row = |(i, point): (usize, &Value)| {
                let values = point.as_array()?.iter().zip(&names);
                let row = values.map(|(tree, name)| {
                    let own = if many { format!("{name}_{{{}}}", i + 1) } else { name.clone() };
                    let value = formula(tree, &names, "k")?;
                    Some(Node::rel(Sign::Equal, Node::var(own), value))
                });
                row.collect::<Option<Vec<Node>>>()
            };
            let mut rows = points.iter().enumerate().map(row).collect::<Option<Vec<_>>>()?;
            let after = match rows.len() {
                0 => return None,
                1 => List(*joint, rows.remove(0)),
                _ => {
                    let rows = rows.into_iter().map(|row| Node::new(List(Joint::Items, row)));
                    List(Joint::Stack, rows.collect())
                }
            };
            let note = tr!("solve.symbolic.there_may_be_more").into();
            (Node::new(after), End::Done(Some(note)))
        }
        Task::Factor => {
            // Anything smaller is done here, and would only make people wait.
            let high = |node: &Node| match &node.kind {
                Pow(_, times) => times.plain().is_some_and(|q| q.is_whole() && q.top > 2),
                _ => false,
            };
            if !problem.any(&high) {
                return None;
            }
            let said = question("factor", vec![whole()?], None)?;
            let after = formula(said.get("value")?, &names, "k")?;
            if !matches!(after.kind, Mul(_) | Pow(..)) || after.key() == problem.key() {
                return None;
            }
            (after, End::Done(None))
        }
        Task::Limit | Task::Sum => {
            let said = question("value", vec![whole()?], None)?;
            (formula(said.get("value")?, &names, "k")?, End::Done(None))
        }
        Task::Slope(_) if slope::only(problem).is_some() && problem.sides().is_none() => {
            let said = question("value", vec![whole()?], None)?;
            (formula(said.get("value")?, &names, "k")?, End::Done(None))
        }
        Task::Area(name) if matches!(problem.kind, Area(_, _, None)) && !problem.has("C") => {
            let said = question("value", vec![whole()?], None)?;
            let mut terms = sized(&formula(said.get("value")?, &names, "k")?, name).terms();
            terms.push(Node::var("C"));
            (Node::sum(terms), End::Done(None))
        }
        Task::Value => {
            let said = question("value", vec![whole()?], None)?;
            let after = formula(said.get("value")?, &names, "k")?;
            let near = |node: &Node| node.value(&|_| None);
            if !check::close(near(problem)?, near(&after)?) {
                return None;
            }
            let note = about(std::slice::from_ref(&after), style);
            (after, End::Done(note))
        }
        _ => return None,
    };
    if after.count() > LARGEST && matches!(end, End::Done(_)) {
        return None;
    }
    let mut story = Story::new(problem, style);
    let (what, why) = (tr!("solve.symbolic.by_sympy"), tr!("solve.symbolic.it_shows_no_steps"));
    if matches!(end, End::Done(_)) {
        story.now = after.clone();
        story.all.push(Change {
            after,
            groups: Vec::new(),
            what: what.into(),
            why: why.into(),
            hop: false,
            long: false,
        });
    }
    (check::fits(problem, task, &story, &end) == Some(true)).then_some((story, end))
}

#[cfg(test)]
mod tests {
    use super::super::{first_task, read};
    use super::*;

    fn read(source: &str) -> Node {
        read::read(source, Style::American).unwrap().node
    }

    #[test]
    fn what_sympy_is_asked_has_no_words_of_the_formula_in_it() {
        let node = read(r"\sum_{n=1}^{\infty}\frac{x}{n^2}=\ln(q)");
        let (_, left, right) = node.sides().unwrap();
        let names = names(&node);
        assert_eq!(names, ["q", "x", "n"]);
        let left = code(left, &names).unwrap();
        assert_eq!(left, "Sum((v[1]/(v[2]**Rational(2,1))),(v[2],Rational(1,1),oo))");
        assert_eq!(code(right, &names).unwrap(), "log(v[0])");
    }

    #[test]
    fn only_what_is_known_is_taken_from_the_answer() {
        let names = ["x".to_owned()];
        let of = |tree: Value| formula(&tree, &names, "k").map(|node| node.key());
        let half = json!(["div", ["pow", ["pi"], ["num", "2"]], ["num", "6"]]);
        assert!(of(half).is_some());
        for wrong in [json!(["erf", ["var", 0]]), json!(["var", 7]), json!(["call", "eval", ["pi"]])] {
            assert!(of(wrong.clone()).is_none(), "{wrong}");
        }
    }

    /// Needs a folder with the three downloaded files in `MUGEN_MATH_PARTS`.
    #[test]
    #[ignore = "needs the downloaded engine"]
    fn the_download_unpacks_and_nothing_runs_for_ever() {
        let folder = PathBuf::from(std::env::var_os("MUGEN_MATH_PARTS").unwrap());
        unpack(&folder).unwrap();
        let home = folder.join("engine");
        assert!(home.join("python.exe").is_file() && !folder.join("engine.new").exists());
        let long = json!({
            "task": "value", "parts": ["sum(range(10**12))"], "letters": 0, "by": null, "seconds": 1,
        });
        let start = std::time::Instant::now();
        assert!(run(&home, &long.to_string(), 1).is_none());
        assert!(start.elapsed() < Duration::from_secs(6));
    }

    /// Needs the folder of an unpacked engine in `MUGEN_MATH_ENGINE`.
    #[test]
    #[ignore = "needs the downloaded engine"]
    fn sympy_answers_what_the_rules_cannot() {
        for (problem, wanted) in [
            (r"\sin(x)+\cos(x)=1", r"\pi k"),
            (r"\sum_{n=1}^{\infty}\frac{1}{n^2}", r"\frac{\pi^{2}}{6}"),
            (r"\sum_{n=1}^{\infty}\frac{n^2}{2^n}", "6"),
            (r"\int_1^{\infty}\frac{1}{x^2}dx", "1"),
            (r"\int_{-\infty}^{\infty}e^{-x^2}dx", r"\sqrt{\pi}"),
            (r"\int e^x\sin(x)dx", "+C"),
            (r"\int\frac{1}{x^3+1}dx", "+C"),
            (r"\int\sqrt{1-x^2}dx", r"\arcsin(x)"),
            ("x^4+4", "x^{2}"),
            ("x+y+z=6;xyz=6;x^2+y^2+z^2=14", "x_{6}"),
            (r"\sin(x)=1", r"\frac{\pi}{2}"),
        ] {
            let solution = first_task(problem, Style::American);
            let solution = solution.unwrap_or_else(|why| panic!("{problem}: {why}"));
            let answer = solution.answer.unwrap().tex;
            println!("{problem}   ->   {answer}   ({:?})", solution.note);
            assert!(answer.contains(wanted), "{problem}: {answer}");
        }
        for problem in [r"\sum_{n=1}^{\infty}\frac{1}{n}", r"\int_1^{\infty}\frac{1}{x}dx"] {
            assert!(first_task(problem, Style::American).is_err(), "{problem}");
        }
    }
}
