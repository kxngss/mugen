//! The functions of a PDF, which turn some numbers into others.

use super::file::Book;
use super::syntax::{Dict, Lexer, Obj};

/// How many functions one may be put together from.
const DEEP: usize = 8;
/// Most steps a program may take.
const STEPS: usize = 20_000;

pub enum Function {
    /// Numbers on a grid, with those in between mixed.
    Table {
        size: Vec<usize>,
        encode: Vec<[f64; 2]>,
        decode: Vec<[f64; 2]>,
        numbers: Vec<f32>,
        domain: Vec<[f64; 2]>,
    },
    Power {
        from: Vec<f64>,
        to: Vec<f64>,
        by: f64,
        domain: [f64; 2],
    },
    Row {
        parts: Vec<Function>,
        bounds: Vec<f64>,
        encode: Vec<[f64; 2]>,
        domain: [f64; 2],
    },
    Program {
        steps: Vec<Step>,
        domain: Vec<[f64; 2]>,
        range: Vec<[f64; 2]>,
    },
    /// Several with one answer each.
    Side(Vec<Function>),
}

pub enum Step {
    Push(f64),
    Do(Box<str>),
    If(Vec<Step>),
    Either(Vec<Step>, Vec<Step>),
}

fn pairs(all: &[f64]) -> Vec<[f64; 2]> {
    all.chunks_exact(2).map(|p| [p[0], p[1]]).collect()
}

fn mapped(v: f64, [a, b]: [f64; 2], [c, d]: [f64; 2]) -> f64 {
    if a == b {
        c
    } else {
        c + (v - a) * (d - c) / (b - a)
    }
}

fn within(v: f64, [a, b]: [f64; 2]) -> f64 {
    v.max(a).min(b.max(a))
}

impl Function {
    pub fn read(book: &Book, object: &Obj) -> Option<Self> {
        Self::deep(book, object, 0)
    }

    fn deep(book: &Book, object: &Obj, depth: usize) -> Option<Self> {
        if depth > DEEP {
            return None;
        }
        let object = book.resolved(object);
        if let Obj::List(all) = &object {
            let all = all.iter().take(64);
            let all: Option<Vec<_>> = all.map(|f| Self::deep(book, f, depth + 1)).collect();
            return all.map(Self::Side);
        }
        let dict: Dict = book.dict(&object)?;
        let numbers = |key: &str| book.numbers(dict.raw(key));
        let domain = pairs(&numbers("Domain"));
        let first = domain.first().copied().unwrap_or([0.0, 1.0]);
        match book.get(&dict, "FunctionType").num()? as i64 {
            0 => {
                let Obj::Stream(stream) = &object else {
                    return None;
                };
                let size: Vec<usize> = numbers("Size").iter().map(|v| *v as usize).collect();
                let range = pairs(&numbers("Range"));
                let bits = book.get(&dict, "BitsPerSample").num()? as usize;
                let count = size
                    .iter()
                    .try_fold(range.len(), |a, b| a.checked_mul(*b))?;
                let known = matches!(bits, 1 | 2 | 4 | 8 | 12 | 16 | 24 | 32);
                if size.is_empty() || size.len() > 4 || size.contains(&0) || !known {
                    return None;
                }
                if domain.len() < size.len() || count > 1 << 24 {
                    return None;
                }
                let bytes = book.unpacked(stream).bytes;
                let most = ((1u64 << bits) - 1) as f64;
                let numbers_ = (0..count).map(|i| {
                    let from = i * bits;
                    let v = (from..from + bits).fold(0u64, |v, bit| {
                        let byte = bytes.get(bit / 8).copied().unwrap_or(0);
                        v << 1 | u64::from(byte >> (7 - bit % 8) & 1)
                    });
                    (v as f64 / most) as f32
                });
                let mut encode = pairs(&numbers("Encode"));
                if encode.len() < size.len() {
                    encode = size.iter().map(|s| [0.0, *s as f64 - 1.0]).collect();
                }
                let mut decode = pairs(&numbers("Decode"));
                if decode.len() < range.len() {
                    decode = range;
                }
                Some(Self::Table {
                    numbers: numbers_.collect(),
                    size,
                    encode,
                    decode,
                    domain,
                })
            }
            2 => {
                let or = |all: Vec<f64>, usual| if all.is_empty() { vec![usual] } else { all };
                Some(Self::Power {
                    from: or(numbers("C0"), 0.0),
                    to: or(numbers("C1"), 1.0),
                    by: book.get(&dict, "N").num().unwrap_or(1.0),
                    domain: first,
                })
            }
            3 => {
                let Obj::List(parts) = book.get(&dict, "Functions") else {
                    return None;
                };
                let parts = parts.iter().take(1024);
                let parts: Option<Vec<_>> = parts.map(|f| Self::deep(book, f, depth + 1)).collect();
                let (parts, bounds) = (parts?, numbers("Bounds"));
                let mut encode = pairs(&numbers("Encode"));
                if parts.is_empty() || bounds.len() + 1 < parts.len() {
                    return None;
                }
                encode.resize(parts.len(), [0.0, 1.0]);
                Some(Self::Row {
                    parts,
                    bounds,
                    encode,
                    domain: first,
                })
            }
            4 => {
                let Obj::Stream(stream) = &object else {
                    return None;
                };
                let bytes = book.unpacked(stream).bytes;
                let mut lexer = Lexer::new(&bytes, 0);
                while lexer.object(false)? != Obj::Word("{".into()) {}
                Some(Self::Program {
                    steps: program(&mut lexer, 0)?,
                    domain,
                    range: pairs(&numbers("Range")),
                })
            }
            _ => None,
        }
    }

    pub fn at(&self, given: &[f64]) -> Vec<f64> {
        let x = given.first().copied().unwrap_or(0.0);
        match self {
            Self::Side(all) => all.iter().flat_map(|f| f.at(given)).collect(),
            Self::Power {
                from,
                to,
                by,
                domain,
            } => {
                let x = within(x, *domain);
                let t = if *by == 1.0 { x } else { x.powf(*by) };
                let t = if t.is_finite() { t } else { 0.0 };
                from.iter().zip(to).map(|(a, b)| a + t * (b - a)).collect()
            }
            Self::Row {
                parts,
                bounds,
                encode,
                domain,
            } => {
                let x = within(x, *domain);
                let count = parts.len();
                let i = bounds.partition_point(|b| *b <= x).min(count - 1);
                let from = if i == 0 { domain[0] } else { bounds[i - 1] };
                let to = if i == count - 1 { domain[1] } else { bounds[i] };
                parts[i].at(&[mapped(x, [from, to], encode[i])])
            }
            Self::Table {
                size,
                encode,
                decode,
                numbers,
                domain,
            } => {
                let axes = size.len();
                let spots: Vec<(usize, f64)> = (0..axes)
                    .map(|i| {
                        let x = within(given.get(i).copied().unwrap_or(0.0), domain[i]);
                        let last = size[i] as f64 - 1.0;
                        let e = mapped(x, domain[i], encode[i]).clamp(0.0, last);
                        let low = e.floor().min((last - 1.0).max(0.0));
                        (low as usize, e - low)
                    })
                    .collect();
                let mut out = vec![0.0; decode.len()];
                for corner in 0..1usize << axes {
                    let (mut at, mut step, mut share) = (0, 1, 1.0);
                    for (i, (low, part)) in spots.iter().enumerate() {
                        let up = corner >> i & 1;
                        share *= if up == 1 { *part } else { 1.0 - part };
                        at += (low + up).min(size[i] - 1) * step;
                        step *= size[i];
                    }
                    if share > 0.0 {
                        for (j, sum) in out.iter_mut().enumerate() {
                            *sum += share * f64::from(numbers[at * decode.len() + j]);
                        }
                    }
                }
                for (v, d) in out.iter_mut().zip(decode) {
                    *v = d[0] + *v * (d[1] - d[0]);
                }
                out
            }
            Self::Program {
                steps,
                domain,
                range,
            } => {
                let given = given.iter().enumerate();
                let given = given.map(|(i, v)| domain.get(i).map_or(*v, |d| within(*v, *d)));
                let mut stack: Vec<f64> = given.collect();
                let mut left = STEPS;
                // What a broken program leaves behind is as good as any answer.
                let _ = run(steps, &mut stack, &mut left);
                let from = stack.len().saturating_sub(range.len());
                let mut out = stack.split_off(from);
                out.resize(range.len(), 0.0);
                for (v, r) in out.iter_mut().zip(range) {
                    *v = within(if v.is_finite() { *v } else { 0.0 }, *r);
                }
                out
            }
        }
    }
}

fn program(lexer: &mut Lexer, depth: usize) -> Option<Vec<Step>> {
    if depth > 32 {
        return None;
    }
    let mut steps = Vec::new();
    let mut held: Vec<Vec<Step>> = Vec::new();
    loop {
        match lexer.object(false)? {
            Obj::Num(v) => steps.push(Step::Push(v)),
            Obj::Bool(v) => steps.push(Step::Push(f64::from(u8::from(v)))),
            Obj::Word(word) => match &*word {
                "{" => held.push(program(lexer, depth + 1)?),
                "}" => return Some(steps),
                "if" => steps.push(Step::If(held.pop()?)),
                "ifelse" => {
                    let other = held.pop()?;
                    steps.push(Step::Either(held.pop()?, other));
                }
                word => steps.push(Step::Do(word.into())),
            },
            _ => return None,
        }
    }
}

fn run(steps: &[Step], stack: &mut Vec<f64>, left: &mut usize) -> Option<()> {
    for step in steps {
        *left = left.checked_sub(1)?;
        if stack.len() > 256 {
            return None;
        }
        match step {
            Step::Push(v) => stack.push(*v),
            Step::If(then) => {
                if stack.pop()? != 0.0 {
                    run(then, stack, left)?;
                }
            }
            Step::Either(then, other) => {
                let way = if stack.pop()? != 0.0 { then } else { other };
                run(way, stack, left)?;
            }
            Step::Do(word) => done(word, stack)?,
        }
    }
    Some(())
}

fn done(word: &str, stack: &mut Vec<f64>) -> Option<()> {
    let truth = |v: bool| f64::from(u8::from(v));
    let one: Option<fn(f64) -> f64> = match word {
        "abs" => Some(f64::abs),
        "neg" => Some(|v| -v),
        "ceiling" => Some(f64::ceil),
        "floor" => Some(f64::floor),
        "round" => Some(f64::round),
        "truncate" | "cvi" => Some(f64::trunc),
        "sqrt" => Some(|v| v.max(0.0).sqrt()),
        "sin" => Some(|v| v.to_radians().sin()),
        "cos" => Some(|v| v.to_radians().cos()),
        "ln" => Some(f64::ln),
        "log" => Some(f64::log10),
        "cvr" => Some(|v| v),
        _ => None,
    };
    if let Some(one) = one {
        let v = stack.last_mut()?;
        *v = one(*v);
        return Some(());
    }
    match word {
        "pop" => {
            stack.pop()?;
        }
        "dup" => stack.push(*stack.last()?),
        "exch" => {
            let last = stack.len().checked_sub(2)?;
            stack.swap(last, last + 1);
        }
        "copy" => {
            let n = stack.pop()? as usize;
            let from = stack.len().checked_sub(n)?;
            (n <= 128).then(|| stack.extend_from_within(from..))?;
        }
        "index" => {
            let n = stack.pop()?.max(0.0) as usize;
            let at = stack.len().checked_sub(n.checked_add(1)?)?;
            stack.push(stack[at]);
        }
        "roll" => {
            let (by, n) = (stack.pop()? as i64, stack.pop()?.max(0.0) as usize);
            let from = stack.len().checked_sub(n)?;
            if n > 0 {
                stack[from..].rotate_right(by.rem_euclid(n as i64) as usize);
            }
        }
        // Whether something holds and the bits of a number are the same thing here.
        "not" => {
            let v = stack.pop()?;
            stack.push(match v {
                0.0 => 1.0,
                1.0 => 0.0,
                v => !(v as i64) as f64,
            });
        }
        _ => {
            let (b, a) = (stack.pop()?, stack.pop()?);
            let (i, j) = (a as i64, b as i64);
            stack.push(match word {
                "add" => a + b,
                "sub" => a - b,
                "mul" => a * b,
                "div" => a / b,
                "idiv" => i.checked_div(j)? as f64,
                "mod" => i.checked_rem(j)? as f64,
                "exp" => a.powf(b),
                "atan" => a.atan2(b).to_degrees().rem_euclid(360.0),
                "eq" => truth(a == b),
                "ne" => truth(a != b),
                "gt" => truth(a > b),
                "ge" => truth(a >= b),
                "lt" => truth(a < b),
                "le" => truth(a <= b),
                "and" => (i & j) as f64,
                "or" => (i | j) as f64,
                "xor" => (i ^ j) as f64,
                "bitshift" if j >= 0 => i.checked_shl(j as u32).unwrap_or(0) as f64,
                "bitshift" => (i >> j.unsigned_abs().min(63)) as f64,
                _ => return None,
            });
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_runs() {
        let text = b"{ dup 0.5 gt { 1 exch sub } { 2 mul } ifelse 3 1 roll exch pop }";
        let mut lexer = Lexer::new(text, 1);
        let steps = program(&mut lexer, 0).unwrap();
        let mut stack = vec![7.0, 8.0, 0.25];
        run(&steps, &mut stack, &mut 100).unwrap();
        assert_eq!(stack, [0.5, 8.0]);
        assert!(run(&steps, &mut vec![], &mut 100).is_none());
    }

    #[test]
    fn numbers_between_others_are_mixed() {
        let table = Function::Table {
            size: vec![2, 2],
            encode: vec![[0.0, 1.0]; 2],
            decode: vec![[0.0, 10.0]],
            numbers: vec![0.0, 1.0, 0.0, 1.0],
            domain: vec![[0.0, 1.0]; 2],
        };
        assert_eq!(table.at(&[0.25, 0.7]), [2.5]);
        assert_eq!(table.at(&[9.0, 9.0]), [10.0]);
        let ramp = |a, b| Function::Power {
            from: vec![a],
            to: vec![b],
            by: 1.0,
            domain: [0.0, 1.0],
        };
        let row = Function::Row {
            parts: vec![ramp(0.0, 1.0), ramp(5.0, 6.0)],
            bounds: vec![0.5],
            encode: vec![[0.0, 1.0], [1.0, 0.0]],
            domain: [0.0, 1.0],
        };
        assert_eq!(row.at(&[0.25]), [0.5]);
        assert_eq!(row.at(&[1.0]), [5.0]);
    }
}
