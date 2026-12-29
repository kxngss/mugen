//! Reading a line piece by piece, and what words in a diagram may hold.

/// A line with what was read of it cut off the front.
#[derive(Clone, Copy, Debug)]
pub struct Scan<'a>(pub &'a str);

impl<'a> Scan<'a> {
    pub fn space(&mut self) -> &mut Self {
        self.0 = self.0.trim_start();
        self
    }

    /// Takes one of these if it is next.
    pub fn eat(&mut self, words: &str) -> bool {
        match self.0.strip_prefix(words) {
            Some(rest) => {
                self.0 = rest;
                true
            }
            None => false,
        }
    }

    pub fn while_in(&mut self, fits: impl Fn(char) -> bool) -> &'a str {
        let end = self.0.find(|c| !fits(c)).unwrap_or(self.0.len());
        let (own, rest) = self.0.split_at(end);
        self.0 = rest;
        own
    }

    /// Everything up to the first of these, which is taken as well. Quotes hold them back.
    pub fn until(&mut self, ends: &[&'static str]) -> Option<(&'a str, &'static str)> {
        let mut quoted = false;
        for (at, c) in self.0.char_indices() {
            quoted ^= c == '"';
            if quoted {
                continue;
            }
            if let Some(end) = ends.iter().find(|end| self.0[at..].starts_with(**end)) {
                let own = &self.0[..at];
                self.0 = &self.0[at + end.len()..];
                return Some((own, end));
            }
        }
        None
    }
}

/// Words as they show: without quotes and marks, and with breaks and signs in place.
pub fn clean(words: &str) -> String {
    let words = words.trim();
    let inner = words.strip_prefix('"').and_then(|w| w.strip_suffix('"'));
    let words = inner.unwrap_or(words).trim();
    let marked = words.strip_prefix('`').and_then(|w| w.strip_suffix('`'));
    let words = match marked {
        Some(marked) => marked.replace("**", ""),
        None => words.to_owned(),
    };
    let mut all = String::with_capacity(words.len());
    let mut rest = words.as_str();
    while let Some(at) = rest.find(['<', '#', '&', '\\']) {
        all.push_str(&rest[..at]);
        rest = &rest[at..];
        let (sign, taken) = special(rest);
        match sign {
            Some(sign) => all.push_str(&sign),
            None => all.push_str(&rest[..1]),
        }
        rest = &rest[if taken == 0 { 1 } else { taken }..];
    }
    all.push_str(rest);
    all.trim().to_owned()
}

/// What stands for something else at the start of `rest`, and how many bytes it is.
fn special(rest: &str) -> (Option<String>, usize) {
    if rest.starts_with("\\n") {
        return (Some("\n".into()), 2);
    }
    if rest.starts_with('<') {
        let Some(end) = rest.find('>') else {
            return (None, 0);
        };
        let tag = rest[1..end].trim_matches(['/', ' ']).to_lowercase();
        let name = tag.split(' ').next().unwrap_or_default();
        return match name {
            "br" => (Some("\n".into()), end + 1),
            "b" | "i" | "u" | "s" | "em" | "strong" | "small" | "sub" | "sup" | "span" | "div"
            | "p" | "code" | "center" | "font" => (Some(String::new()), end + 1),
            _ => (None, 0),
        };
    }
    let Some(end) = rest.find(';').filter(|end| (2..=10).contains(end)) else {
        return (None, 0);
    };
    let name = rest[1..end].trim_start_matches('#');
    let sign = match name {
        "quot" => "\"",
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "nbsp" => " ",
        "apos" => "'",
        "semi" => ";",
        "colon" => ":",
        "hash" => "#",
        _ => {
            let code = match name.strip_prefix('x') {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => name.parse().ok(),
            };
            let sign = code.and_then(char::from_u32).filter(|c| !c.is_control());
            return (sign.map(String::from), if sign.is_some() { end + 1 } else { 0 });
        }
    };
    (Some(sign.into()), end + 1)
}
