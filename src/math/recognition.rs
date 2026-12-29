//! Reads formulas off the board. What is drawn there goes into a small picture, and a model that
//! runs on this computer writes its LaTeX down. The model is downloaded once. Nothing of the board
//! ever leaves the computer.

mod ink_to_image;
mod model;
mod model_files;

pub use model_files::MODEL;

use crate::canvas::WAKE;
use crate::object::Object;
use rune::Color;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SendError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// How long the model stays in memory with nothing to read.
const REST: Duration = Duration::from_secs(180);
const BROKE: &str = "The recognizer broke off";

/// What is to be read.
pub struct Ask {
    /// From the back to the front.
    pub objects: Vec<Arc<Object>>,
    /// The part of the world that is looked at: left, top, right, bottom.
    pub area: [f64; 4],
    pub paper: Color,
    pub ink: Color,
    /// Whether every line is a formula of its own.
    pub each: bool,
}

/// A formula that was read.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub source: String,
    /// How sure the model is of the sign it is least sure of, from 0 to 1.
    pub sure: f64,
    /// Where in the world it stands.
    pub at: [f64; 4],
}

type Answer = Result<Vec<Found>, String>;

/// Something that is being read. Nobody goes on with it once this is dropped.
pub struct Reading {
    done: Receiver<Answer>,
    stop: Arc<AtomicBool>,
}

impl Reading {
    /// What was read, once it is there.
    pub fn answer(&self) -> Option<Answer> {
        match self.done.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(crate::interface::i18n::label(BROKE).into())),
        }
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Job {
    ask: Ask,
    tell: Sender<Answer>,
    stop: Arc<AtomicBool>,
}

/// The way to the thread that reads, while there is one.
static DESK: Mutex<Option<Sender<Job>>> = Mutex::new(None);

/// Reads on another thread. One thing is read after the other.
pub fn read(ask: Ask) -> Reading {
    let (tell, done) = channel();
    let stop = Arc::<AtomicBool>::default();
    let reading = Reading {
        done,
        stop: stop.clone(),
    };
    let job = Job { ask, tell, stop };
    let mut desk = DESK.lock().unwrap_or_else(PoisonError::into_inner);
    let job = match &*desk {
        Some(to) => match to.send(job) {
            Ok(()) => return reading,
            Err(SendError(job)) => job,
        },
        None => job,
    };
    let (to, jobs) = channel();
    let _ = to.send(job);
    let started = std::thread::Builder::new()
        .name("math reader".into())
        .stack_size(16 << 20)
        .spawn(move || work(&jobs));
    // Without a thread the job is gone by now, which its reading hears of.
    *desk = started.is_ok().then_some(to);
    reading
}

/// Reads what comes in, and lets go of the model when nothing has for a while.
fn work(jobs: &Receiver<Job>) {
    let mut eyes = None;
    loop {
        let job = match jobs.recv_timeout(REST) {
            Ok(job) => job,
            Err(_) => {
                let mut desk = DESK.lock().unwrap_or_else(PoisonError::into_inner);
                // Nobody can send while this holds the desk.
                match jobs.try_recv() {
                    Ok(job) => job,
                    Err(_) => {
                        *desk = None;
                        return;
                    }
                }
            }
        };
        let read = catch_unwind(AssertUnwindSafe(|| look(&mut eyes, &job)));
        let answer = read.unwrap_or_else(|_| {
            eyes = None;
            Err(crate::interface::i18n::label(BROKE).into())
        });
        let _ = job.tell.send(answer);
        if let Some(wake) = WAKE.get() {
            wake();
        }
    }
}

fn look(eyes: &mut Option<model::Eyes>, job: &Job) -> Answer {
    let gone = || job.stop.load(Ordering::Relaxed);
    if gone() {
        return Ok(Vec::new());
    }
    let sights = ink_to_image::of(&job.ask, &job.stop);
    if sights.is_empty() || gone() {
        return Ok(Vec::new());
    }
    let eyes = match eyes {
        Some(eyes) => eyes,
        None => eyes.insert(model_files::open()?),
    };
    let mut all = Vec::new();
    for sight in sights {
        let Some((words, sure)) = eyes.read(sight.picture, &job.stop)? else {
            continue;
        };
        if let Some(source) = formula(&words) {
            all.push(Found {
                source,
                sure,
                at: sight.at,
            });
        }
    }
    Ok(all)
}

/// The LaTeX in what the model wrote: formulas between `\(` and `\)` or `\[` and `\]`, with words
/// around them. Without a formula there is no math in the picture.
fn formula(words: &str) -> Option<String> {
    let mut parts = Vec::new();
    let mut rest = words;
    let mut math = false;
    while let Some(at) = [r"\(", r"\["]
        .iter()
        .filter_map(|open| rest.find(open))
        .min()
    {
        let inline = rest[at..].starts_with(r"\(");
        let close = if inline { r"\)" } else { r"\]" };
        parts.extend(plain(&rest[..at]));
        let inside = &rest[at + 2..];
        let end = inside.find(close);
        let own = tidy(&inside[..end.unwrap_or(inside.len())]);
        if !own.is_empty() {
            math = true;
            // Formulas that stand alone stand under each other.
            if !inline && !parts.is_empty() {
                parts.push("\\\\\n".into());
            }
            parts.push(own);
        }
        rest = end.map_or("", |end| &inside[end + 2..]);
    }
    parts.extend(plain(rest));
    let all: String = parts.concat();
    (math && !all.trim().is_empty()).then(|| all.trim().to_owned())
}

/// Words beside a formula, as a part of it.
fn plain(words: &str) -> Option<String> {
    let kept: String = words
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '\\' | '{' | '}' | '$' | '%' | '#' | '&' | '^' | '_' | '~'
            )
        })
        .collect();
    let trimmed = kept.trim();
    // A comma after a formula needs no letters of its own.
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().all(|c| c.is_ascii_punctuation()) {
        return Some(trimmed.into());
    }
    Some(format!(r"\text{{ {trimmed} }}"))
}

/// After these a plus or minus belongs to what follows it.
const BEFORE_A_SIGN: [&str; 11] = [
    r"\\", r"\pm", r"\mp", r"\cdot", r"\times", r"\to", r"\le", r"\ge", r"\leq", r"\geq", r"\neq",
];

/// The model leaves out what LaTeX can do without. This writes `3x+2^2=5` as `3x + 2^{2} = 5`,
/// which is easier to read and to change.
fn tidy(source: &str) -> String {
    let mut out = String::with_capacity(source.len() * 2);
    let mut depth = 0i32;
    let signs: Vec<char> = source.trim().chars().collect();
    let mut i = 0;
    while i < signs.len() {
        let c = signs[i];
        i += 1;
        match c {
            '\\' => {
                // A command goes over as it is, a sign after a backslash too.
                out.push(c);
                let Some(&next) = signs.get(i) else { break };
                out.push(next);
                i += 1;
                while next.is_ascii_alphabetic()
                    && signs.get(i).is_some_and(char::is_ascii_alphabetic)
                {
                    out.push(signs[i]);
                    i += 1;
                }
            }
            '^' | '_' => {
                out.push(c);
                while signs.get(i) == Some(&' ') {
                    i += 1;
                }
                if let Some(next) = signs.get(i).filter(|c| c.is_ascii_alphanumeric()) {
                    out.extend(['{', *next, '}']);
                    i += 1;
                }
            }
            '=' | '+' | '-' | '<' | '>' if depth == 0 => {
                let before = out.trim_end();
                // A sign that belongs to what follows stays with it, as in `-b` and `(-1)`.
                let alone = before.is_empty()
                    || before
                        .ends_with(['(', '[', '{', '=', '+', '-', '<', '>', ',', '&', '|', '/'])
                    || BEFORE_A_SIGN.iter().any(|word| before.ends_with(word));
                if alone {
                    out.push(c);
                } else {
                    out.truncate(before.len());
                    out.extend([' ', c, ' ']);
                }
                while signs.get(i) == Some(&' ') {
                    i += 1;
                }
            }
            ' ' if out.is_empty() || out.ends_with(' ') => {}
            _ => {
                depth += match c {
                    '{' => 1,
                    '}' => -1,
                    _ => 0,
                };
                out.push(c);
            }
        }
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_model_writes_becomes_one_formula() {
        let read = |words: &str| formula(words).unwrap_or_default();
        assert_eq!(read(r"\[3x+2^2=5\]"), "3x + 2^{2} = 5");
        assert_eq!(read(r"\(x = -b \pm c\)"), r"x = -b \pm c");
        assert_eq!(read(r"\[a_n=a_{1}+(n-1)d\]"), "a_{n} = a_{1} + (n - 1)d");
        assert_eq!(read(r"\[\frac{a+b}{2}\]"), r"\frac{a+b}{2}");
        assert_eq!(read(r"\[a=1\] \[b=2\]"), "a = 1\\\\\nb = 2");
        assert_eq!(read(r"Let \(x=1\)."), r"\text{ Let }x = 1.");
        // Cut off in the middle.
        assert_eq!(read(r"\[e^{i\pi}+1"), r"e^{i\pi} + 1");
        // Words alone are no math.
        assert_eq!(formula("Buy some milk"), None);
        assert_eq!(formula(r"\[ \]"), None);
        assert_eq!(formula(""), None);
    }
}
