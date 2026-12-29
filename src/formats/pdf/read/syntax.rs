//! The words of a PDF: numbers, names, strings, lists and dictionaries.

use std::rc::Rc;

/// How deep lists may lie in each other.
const DEEP: usize = 64;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Obj {
    #[default]
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<[u8]>),
    Name(Rc<str>),
    List(Rc<Vec<Obj>>),
    Dict(Rc<Dict>),
    Stream(Rc<Stream>),
    /// Another object of the file, by its number.
    Ref(u32),
    /// A word that is none of these, which tells what to do.
    Word(Rc<str>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dict(pub Vec<(Rc<str>, Obj)>);

/// A dictionary with bytes that are still packed.
#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub dict: Dict,
    /// Where its bytes are, or the bytes themselves if they are not in the file as they are.
    pub from: usize,
    pub to: usize,
    pub own: Option<Rc<[u8]>>,
}

impl Dict {
    /// The value of a key as it is written, which may be a reference.
    pub fn raw(&self, key: &str) -> &Obj {
        // Of several, the last one counts.
        let found = self.0.iter().rfind(|(name, _)| &**name == key);
        found.map_or(&Obj::Null, |(_, value)| value)
    }
}

impl Obj {
    pub fn num(&self) -> Option<f64> {
        match self {
            Self::Num(v) => Some(*v),
            _ => None,
        }
    }

    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Name(name) => Some(name),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        *self == Self::Null
    }
}

pub fn is_space(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_mark(b: u8) -> bool {
    matches!(
        b,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

/// Reads one thing after the other. Never fails: what makes no sense is skipped.
#[derive(Clone)]
pub struct Lexer<'a> {
    pub bytes: &'a [u8],
    pub at: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(bytes: &'a [u8], at: usize) -> Self {
        // Files say where to look, and may be wrong.
        Self {
            bytes,
            at: at.min(bytes.len()),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    pub fn space(&mut self) {
        while let Some(b) = self.peek() {
            if b == b'%' {
                while self.peek().is_some_and(|b| b != b'\n' && b != b'\r') {
                    self.at += 1;
                }
            } else if is_space(b) {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    fn word(&mut self) -> &'a [u8] {
        let from = self.at;
        while self.peek().is_some_and(|b| !is_space(b) && !is_mark(b)) {
            self.at += 1;
        }
        &self.bytes[from..self.at]
    }

    /// The next object, with references if `refs`. `None` at the end.
    pub fn object(&mut self, refs: bool) -> Option<Obj> {
        let object = self.deep(refs, 0);
        // What is cut off may end past the end.
        self.at = self.at.min(self.bytes.len());
        object
    }

    fn deep(&mut self, refs: bool, depth: usize) -> Option<Obj> {
        loop {
            self.space();
            let b = self.peek()?;
            match b {
                b'(' => return Some(Obj::Str(self.string().into())),
                b'/' => {
                    self.at += 1;
                    return Some(Obj::Name(named(self.word()).into()));
                }
                b'<' if self.bytes.get(self.at + 1) == Some(&b'<') => {
                    self.at += 2;
                    return Some(self.dict(refs, depth));
                }
                b'<' => return Some(Obj::Str(self.hex().into())),
                b'[' => {
                    self.at += 1;
                    let mut all = Vec::new();
                    loop {
                        self.space();
                        if self.peek().is_none_or(|b| b == b']') {
                            self.at += 1;
                            break;
                        }
                        let before = self.at;
                        if depth < DEEP
                            && let Some(object) = self.deep(refs, depth + 1)
                        {
                            all.push(object);
                        }
                        if self.at == before {
                            self.at += 1;
                        }
                    }
                    return Some(Obj::List(Rc::new(all)));
                }
                b')' | b'>' | b']' | b'{' | b'}' => {
                    // Curly ones are for programs, which are read word by word.
                    self.at += 1;
                    if matches!(b, b'{' | b'}') {
                        return Some(Obj::Word(if b == b'{' { "{" } else { "}" }.into()));
                    }
                    if depth > 0 {
                        return None;
                    }
                }
                _ => return Some(self.plain(refs)),
            }
        }
    }

    fn plain(&mut self, refs: bool) -> Obj {
        let word = self.word();
        if let Some(v) = number(word) {
            if refs && v >= 0.0 && v.fract() == 0.0 && word.iter().all(u8::is_ascii_digit) {
                // Two whole numbers and an R stand for another object.
                let mut ahead = self.clone();
                ahead.space();
                let second = ahead.word();
                if !second.is_empty() && second.iter().all(u8::is_ascii_digit) {
                    ahead.space();
                    if ahead.word() == b"R" {
                        self.at = ahead.at;
                        return Obj::Ref(v as u32);
                    }
                }
            }
            return Obj::Num(v);
        }
        match word {
            b"true" => Obj::Bool(true),
            b"false" => Obj::Bool(false),
            b"null" => Obj::Null,
            _ => Obj::Word(String::from_utf8_lossy(word).into()),
        }
    }

    fn dict(&mut self, refs: bool, depth: usize) -> Obj {
        let mut all = Vec::new();
        loop {
            self.space();
            match self.peek() {
                None => break,
                Some(b'>') => {
                    self.at += 1;
                    if self.peek() == Some(b'>') {
                        self.at += 1;
                    }
                    break;
                }
                Some(b'/') => {
                    self.at += 1;
                    let key = named(self.word());
                    self.space();
                    // A key without a value, right before the end.
                    if self.peek() == Some(b'>') && self.bytes.get(self.at + 1) == Some(&b'>') {
                        continue;
                    }
                    if depth >= DEEP {
                        self.at += 1;
                        continue;
                    }
                    let before = self.at;
                    match self.deep(refs, depth + 1) {
                        // The file goes on without having closed it.
                        Some(Obj::Word(word)) if matches!(&*word, "endobj" | "stream") => {
                            self.at = before;
                            break;
                        }
                        Some(value) => all.push((key.into(), value)),
                        None => break,
                    }
                }
                Some(_) => {
                    let before = self.at;
                    if let Some(Obj::Word(word)) = self.deep(refs, DEEP)
                        && matches!(&*word, "endobj" | "stream")
                    {
                        self.at = before;
                        break;
                    }
                    if self.at == before {
                        self.at += 1;
                    }
                }
            }
        }
        Obj::Dict(Rc::new(Dict(all)))
    }

    fn string(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut depth = 0;
        while let Some(b) = self.peek() {
            self.at += 1;
            match b {
                b'(' => {
                    depth += 1;
                    if depth > 1 {
                        out.push(b);
                    }
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(b);
                }
                b'\\' => {
                    let Some(b) = self.peek() else { break };
                    self.at += 1;
                    match b {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut v = u32::from(b - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(b @ b'0'..=b'7') => {
                                        v = v * 8 + u32::from(b - b'0');
                                        self.at += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push(v as u8);
                        }
                        // The line goes on below.
                        b'\r' => {
                            if self.peek() == Some(b'\n') {
                                self.at += 1;
                            }
                        }
                        b'\n' => {}
                        _ => out.push(b),
                    }
                }
                _ => out.push(b),
            }
        }
        out
    }

    fn hex(&mut self) -> Vec<u8> {
        self.at += 1;
        let from = self.at;
        while self.peek().is_some_and(|b| b != b'>') {
            self.at += 1;
        }
        let digits = &self.bytes[from..self.at];
        self.at = (self.at + 1).min(self.bytes.len());
        unhex(digits)
    }
}

pub fn unhex(digits: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = digits
        .iter()
        .filter_map(|b| char::from(*b).to_digit(16).map(|v| v as u8))
        .collect();
    let pair = |p: &[u8]| p[0] << 4 | p.get(1).copied().unwrap_or(0);
    digits.chunks(2).map(pair).collect()
}

/// A number the way files have them, some of which bend the rules.
fn number(word: &[u8]) -> Option<f64> {
    let first = *word.first()?;
    if !matches!(first, b'0'..=b'9' | b'+' | b'-' | b'.') {
        return None;
    }
    let (mut sign, mut at) = (1.0, 0);
    while let Some(b @ (b'+' | b'-')) = word.get(at) {
        if *b == b'-' {
            sign = -1.0;
        }
        at += 1;
    }
    let (mut value, mut part, mut any) = (0.0, 0.0, false);
    for b in &word[at..] {
        match b {
            b'0'..=b'9' => {
                any = true;
                let digit = f64::from(b - b'0');
                if part == 0.0 {
                    value = value * 10.0 + digit;
                } else {
                    value += digit * part;
                    part /= 10.0;
                }
            }
            b'.' if part == 0.0 => part = 0.1,
            // Some write 12-34 for 12.
            b'-' if any => break,
            _ => return None,
        }
    }
    (any || part > 0.0).then_some((sign * value).clamp(-1e15, 1e15))
}

/// A name with its written-out bytes put back.
fn named(word: &[u8]) -> String {
    if !word.contains(&b'#') {
        return String::from_utf8_lossy(word).into_owned();
    }
    let mut out = Vec::new();
    let mut at = 0;
    while at < word.len() {
        let digits = word
            .get(at + 1..at + 3)
            .filter(|d| word[at] == b'#' && d.iter().all(u8::is_ascii_hexdigit));
        match digits {
            Some(digits) => {
                out.extend(unhex(digits));
                at += 3;
            }
            None => {
                out.push(word[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &[u8]) -> Obj {
        Lexer::new(text, 0).object(true).unwrap_or_default()
    }

    #[test]
    fn words_are_read_as_they_are_meant() {
        assert_eq!(read(b" % note\n -12.50"), Obj::Num(-12.5));
        assert_eq!(read(b"--7"), Obj::Num(-7.0));
        assert_eq!(read(b".5"), Obj::Num(0.5));
        assert_eq!(read(b"12 0 R"), Obj::Ref(12));
        assert_eq!(
            read(b"(a\\(b\\051(c)\\n)"),
            Obj::Str(b"a(b)(c)\n"[..].into())
        );
        assert_eq!(read(b"<48 6>"), Obj::Str(b"H\x60"[..].into()));
        assert_eq!(read(b"/A#20B"), Obj::Name("A B".into()));
        let Obj::Dict(dict) = read(b"<</A[1 2 0 R(x)]/B<</C/D>>/E true>>") else {
            panic!();
        };
        assert_eq!(dict.raw("E"), &Obj::Bool(true));
        let Obj::List(list) = dict.raw("A") else {
            panic!();
        };
        assert_eq!(list[1], Obj::Ref(2));
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn nonsense_comes_to_an_end() {
        for text in [
            &b"<<"[..],
            b"[",
            b"(",
            b"<",
            b"<</A",
            b"<</A>>",
            b">>",
            b"[[[[",
            b"/",
            b"\\",
            b"<<1 2>>",
            b"[)]",
            b"<<)/A 1>>",
        ] {
            let mut lexer = Lexer::new(text, 0);
            for _ in 0..20 {
                if lexer.object(true).is_none() {
                    break;
                }
            }
            assert!(lexer.at + 1 >= text.len(), "{text:?} {}", lexer.at);
        }
        let deep = b"[".repeat(1 << 20);
        read(&deep);
        let deep = b"<</A".repeat(1 << 18);
        read(&deep);
    }
}
