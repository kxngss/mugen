//! Words with a look of their own inside a text: a colour, a highlight, bold and so on.

use crate::object::link::Link;

/// What some words have on top of the look of the whole text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub color: Option<u32>,
    /// The highlight behind them.
    pub back: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// Set as code: every letter as wide as the others, on a shade.
    pub code: bool,
    /// Where they lead.
    pub link: Option<Link>,
}

#[derive(Clone, Debug, PartialEq)]
struct Part {
    from: usize,
    to: usize,
    style: Style,
}

/// The styled parts of a text, by the bytes they cover: in order, apart and never plain.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts(Vec<Part>);

crate::file::stored!(Part { from, to, style } or Self { from: 0, to: 0, style: Style::default() });

impl crate::file::Stored for Parts {
    fn store(&self) -> rune::rune_json::Value {
        self.0.store()
    }

    fn restore(from: &rune::rune_json::Value) -> Option<Self> {
        Vec::restore(from).map(Self)
    }
}

impl Parts {
    /// Lets go of what does not cover whole letters of `words`.
    pub fn suit(&mut self, words: &str) {
        self.0.retain(|part| {
            let ends = [part.from, part.to];
            part.from < part.to && ends.into_iter().all(|at| words.is_char_boundary(at))
        });
    }

    /// Words in colours. What does not lie in order is left out.
    pub fn colored(all: impl Iterator<Item = (std::ops::Range<usize>, u32)>) -> Self {
        let mut parts: Vec<Part> = Vec::new();
        for (range, color) in all {
            let last = parts.last().map_or(0, |part| part.to);
            if range.start < range.end && range.start >= last {
                parts.push(Part {
                    from: range.start,
                    to: range.end,
                    style: Style {
                        color: Some(color),
                        ..Style::default()
                    },
                });
            }
        }
        Self(parts)
    }

    /// Puts other styles over these. What they leave open stays as it is.
    pub fn cover(&mut self, over: &Self) {
        for part in &over.0 {
            let top = &part.style;
            self.restyle(part.from, part.to, |style| {
                *style = Style {
                    color: top.color.or(style.color.filter(|_| top.link.is_none())),
                    ..top.clone()
                };
            });
        }
    }

    /// The stretches of `from..to` that are styled, counted from `from`.
    pub fn within(
        &self,
        from: usize,
        to: usize,
    ) -> impl Iterator<Item = (usize, usize, Style)> + '_ {
        // They lie in order, and code has thousands of them.
        let first = self.0.partition_point(|p| p.to <= from);
        self.0[first..]
            .iter()
            .take_while(move |p| p.from < to)
            .map(move |p| (p.from.max(from), p.to.min(to), p))
            .filter(|(a, b, _)| a < b)
            .map(move |(a, b, p)| (a - from, b - from, p.style.clone()))
    }

    /// The styles of a stretch of the text alone.
    pub fn part(&self, range: std::ops::Range<usize>) -> Self {
        Self(
            self.within(range.start, range.end)
                .map(|(from, to, style)| Part { from, to, style })
                .collect(),
        )
    }

    /// What all of `from..to` has in common.
    pub fn common(&self, from: usize, to: usize) -> Style {
        let mut at = 0;
        let mut all: Option<Style> = None;
        let mut meet = |style: Style| {
            all = Some(match all.take() {
                None => style,
                Some(all) => Style {
                    color: all.color.filter(|_| all.color == style.color),
                    back: all.back.filter(|_| all.back == style.back),
                    bold: all.bold && style.bold,
                    italic: all.italic && style.italic,
                    underline: all.underline && style.underline,
                    strike: all.strike && style.strike,
                    code: all.code && style.code,
                    link: all.link.filter(|link| Some(link) == style.link.as_ref()),
                },
            });
        };
        for (a, b, style) in self.within(from, to) {
            if a > at {
                meet(Style::default());
            }
            meet(style);
            at = b;
        }
        if at < to.saturating_sub(from) {
            meet(Style::default());
        }
        all.unwrap_or_default()
    }

    /// Changes the style of `from..to` and of nothing else.
    pub fn restyle(&mut self, from: usize, to: usize, change: impl Fn(&mut Style)) {
        if from >= to {
            return;
        }
        let mut next = Vec::new();
        for part in &self.0 {
            next.push(Part {
                to: part.to.min(from),
                ..part.clone()
            });
            next.push(Part {
                from: part.from.max(to),
                ..part.clone()
            });
        }
        let mut changed = |a: usize, b: usize, mut style: Style| {
            change(&mut style);
            next.push(Part {
                from: from + a,
                to: from + b,
                style,
            });
        };
        let mut at = 0;
        for (a, b, style) in self.within(from, to) {
            changed(at, a, Style::default());
            changed(a, b, style);
            at = b;
        }
        changed(at, to - from, Style::default());
        self.0 = next;
        self.tidy();
    }

    /// Follows an edit of the words. What is typed inside a part or at its end belongs to it, and
    /// so does what replaces it.
    pub fn typed(&mut self, before: &str, after: &str) {
        if self.0.is_empty() || before == after {
            return;
        }
        let same = |a: &str, b: &str| -> usize {
            a.chars()
                .zip(b.chars())
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a.len_utf8())
                .sum()
        };
        let start = same(before, after);
        let end: usize = before[start..]
            .chars()
            .rev()
            .zip(after[start..].chars().rev())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum();
        // Where the changed stretch ended, and where it ends now.
        let (old, new) = (before.len() - end, after.len() - end);
        // What is typed right after a link looks like it, but does not lead anywhere.
        let past = (self.0.iter())
            .find(|part| part.to == start && old == start && part.style.link.is_some())
            .map(|part| Style {
                link: None,
                ..part.style.clone()
            });
        for part in &mut self.0 {
            if past.is_some() && part.to == start {
                continue;
            }
            let replaced = part.from == start && old > start && part.to >= old;
            if part.from >= old && !replaced {
                part.from = part.from - old + new;
            } else if part.from >= start && !replaced {
                part.from = new;
            }
            if part.to >= old {
                part.to = part.to - old + new;
            } else if part.to > start {
                part.to = new;
            }
        }
        if let Some(style) = past {
            self.0.push(Part {
                from: start,
                to: new,
                style,
            });
        }
        self.tidy();
    }

    /// Follows other words in the place of `from..to`, which take on the style of its first letter.
    pub fn replaced(&mut self, from: usize, to: usize, len: usize) {
        for part in &mut self.0 {
            let first = part.from <= from && part.to > from;
            if part.from > from {
                part.from = part.from.max(to) - to + from + len;
            }
            if part.to >= to {
                part.to = part.to - to + from + len;
            } else if first {
                part.to = from + len;
            } else if part.to > from {
                // It was only on letters that are gone.
                part.to = part.from;
            }
        }
        self.tidy();
    }

    /// Whether any of the words lead somewhere.
    pub fn linked(&self) -> bool {
        self.0.iter().any(|part| part.style.link.is_some())
    }

    /// Goes through where the words lead. What `change` gives nothing for leads nowhere any more.
    pub fn relink(&mut self, change: &impl Fn(&Link) -> Option<Link>) {
        for part in &mut self.0 {
            part.style.link = part.style.link.as_ref().and_then(change);
        }
        self.tidy();
    }

    fn tidy(&mut self) {
        self.0
            .retain(|p| p.from < p.to && p.style != Style::default());
        self.0.sort_by_key(|p| p.from);
        self.0.dedup_by(|next, last| {
            let joins = last.to == next.from && last.style == next.style;
            if joins {
                last.to = next.to;
            }
            joins
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold(on: bool) -> impl Fn(&mut Style) {
        move |style| style.bold = on
    }

    fn list(parts: &Parts) -> Vec<(usize, usize)> {
        parts.0.iter().map(|p| (p.from, p.to)).collect()
    }

    #[test]
    fn styles_split_and_join() {
        let mut parts = Parts::default();
        parts.restyle(2, 10, bold(true));
        parts.restyle(4, 6, |s| s.color = Some(1));
        assert_eq!(list(&parts), [(2, 4), (4, 6), (6, 10)]);
        assert!(parts.common(2, 10).bold && parts.common(2, 10).color.is_none());
        assert!(!parts.common(0, 4).bold && !parts.common(8, 12).bold);
        assert_eq!(parts.common(4, 6).color, Some(1));
        parts.restyle(0, 12, |s| s.color = None);
        assert_eq!(list(&parts), [(2, 10)]);
        parts.restyle(4, 6, bold(false));
        assert_eq!(list(&parts), [(2, 4), (6, 10)]);
        parts.restyle(0, 99, |s| *s = Style::default());
        assert_eq!(parts, Parts::default());
    }

    #[test]
    fn styles_stay_around_replaced_words() {
        let after = |from: usize, to: usize, len: usize| {
            let mut parts = Parts::default();
            parts.restyle(4, 7, bold(true));
            parts.replaced(from, to, len);
            list(&parts)
        };
        // Before it, all of it, its beginning, its end, inside it and after it.
        assert_eq!(after(0, 3, 5), [(6, 9)]);
        assert_eq!(after(4, 7, 1), [(4, 5)]);
        assert_eq!(after(2, 5, 1), [(3, 5)]);
        assert_eq!(after(6, 9, 4), [(4, 10)]);
        assert_eq!(after(5, 6, 0), [(4, 6)]);
        assert_eq!(after(8, 9, 3), [(4, 7)]);
        assert_eq!(after(0, 9, 3), []);
    }

    #[test]
    fn styles_follow_typing() {
        let after = |from: &str, to: &str| {
            let mut parts = Parts::default();
            parts.restyle(4, 7, bold(true));
            parts.typed(from, to);
            list(&parts)
        };
        assert_eq!(after("one two six", "a one two six"), [(6, 9)]);
        assert_eq!(after("one two six", "one twos six"), [(4, 8)]);
        assert_eq!(after("one two six", "one twxo six"), [(4, 8)]);
        assert_eq!(after("one two six", "one two! six"), [(4, 8)]);
        assert_eq!(after("one two six", "one  six"), []);
        assert_eq!(after("one two six", "one 9 six"), [(4, 5)]);
        assert_eq!(after("one two six", "one tsix"), [(4, 5)]);
        // A link ends where it ended.
        let mut parts = Parts::default();
        parts.restyle(4, 7, |s| s.link = Some(Link::Page(1)));
        parts.typed("one two", "one two!");
        assert_eq!(list(&parts), [(4, 7)]);
        parts.typed("one two!", "one twoo!");
        assert_eq!(list(&parts), [(4, 7)]);
        parts.typed("one twoo!", "one twwoo!");
        assert_eq!(list(&parts), [(4, 8)]);
        // Letters of more than one byte.
        assert_eq!(after("één zè", "één zèè"), [(4, 7)]);
    }
}
