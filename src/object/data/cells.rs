//! What is written in the cells: numbers as people type them, and tables from other programs.

/// The number a cell holds, however it is written: `1,234.5`, `1.234,5`, `12,5 %` or `€ 40`.
pub fn number(words: &str) -> Option<f64> {
    let mut digits: String = words
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '\'' | '’' | '%' | '$' | '€' | '£' | '¥'))
        .map(|c| if c == '−' { '-' } else { c })
        .collect();
    if !digits
        .chars()
        .all(|c| c.is_ascii_digit() || ".,+-".contains(c))
    {
        return None;
    }
    let count = |c| digits.matches(c).count();
    // The mark that stands before the decimals, if there is one.
    let decimal = match (count(','), count('.')) {
        (0, 1) => Some('.'),
        (1, 0) => {
            let (whole, rest) = digits.split_once(',')?;
            let whole = whole.trim_start_matches(['-', '+']);
            let thousands = rest.len() == 3 && !whole.is_empty() && whole != "0";
            (!thousands).then_some(',')
        }
        (0, _) | (_, 0) => None,
        _ if digits.rfind(',') > digits.rfind('.') => Some(','),
        _ => Some('.'),
    };
    if let Some(mark) = decimal
        && count(mark) > 1
    {
        return None;
    }
    digits.retain(|c| !matches!(c, ',' | '.') || Some(c) == decimal);
    let n: f64 = digits.replace(',', ".").parse().ok()?;
    n.is_finite().then_some(n)
}

/// Rows of cells from words with tabs between them, as spreadsheets copy them.
pub fn tabbed(words: &str) -> Option<Vec<Vec<String>>> {
    if !words.contains('\t') {
        return None;
    }
    let words = words.replace("\r\n", "\n");
    let words = words.strip_suffix('\n').unwrap_or(&words);
    let plain = || {
        let cells = |line: &str| line.split('\t').map(str::to_owned).collect();
        words.split('\n').map(cells).collect()
    };
    Some(quoted(words).unwrap_or_else(plain))
}

/// The same where cells with line breaks are in quotes. `None` if the quotes do not add up.
fn quoted(words: &str) -> Option<Vec<Vec<String>>> {
    let mut rows = vec![vec![String::new()]];
    let mut inside = false;
    let mut chars = words.chars().peekable();
    while let Some(c) = chars.next() {
        let row = rows.last_mut()?;
        let cell = row.last_mut()?;
        match c {
            '"' if inside => {
                if chars.next_if_eq(&'"').is_some() {
                    cell.push('"');
                } else if matches!(chars.peek(), None | Some('\t' | '\n')) {
                    inside = false;
                } else {
                    return None;
                }
            }
            '"' if cell.is_empty() => inside = true,
            '\t' if !inside => row.push(String::new()),
            '\n' if !inside => rows.push(vec![String::new()]),
            c => cell.push(c),
        }
    }
    (!inside).then_some(rows)
}

/// How numbers in a chart are written.
pub struct Format<'a> {
    /// Places after the point, or as many as it takes.
    pub places: Option<usize>,
    /// 12K instead of 12,000.
    pub short: bool,
    pub before: &'a str,
    pub after: &'a str,
}

impl Format<'_> {
    pub fn write(&self, n: f64) -> String {
        let size = n.abs();
        let (n, letter) = match size {
            _ if !self.short || size < 1e4 => (n, ""),
            _ if size < 1e6 => (n / 1e3, "K"),
            _ if size < 1e9 => (n / 1e6, "M"),
            _ => (n / 1e9, "B"),
        };
        let mut digits = match self.places {
            Some(places) => format!("{:.places$}", n.abs()),
            None => {
                let digits = format!("{:.2}", n.abs());
                digits.trim_end_matches('0').trim_end_matches('.').into()
            }
        };
        let whole = digits.find('.').unwrap_or(digits.len());
        for at in (1..whole).rev().filter(|at| (whole - at) % 3 == 0) {
            digits.insert(at, ',');
        }
        let zero = digits.chars().all(|c| matches!(c, '0' | '.'));
        let sign = if n < 0.0 && !zero { "−" } else { "" };
        format!("{sign}{}{digits}{letter}{}", self.before, self.after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_however_they_are_written() {
        for (words, n) in [
            ("42", 42.0),
            (" −3.5 ", -3.5),
            ("1,234.5", 1234.5),
            ("1.234,5", 1234.5),
            ("1,234", 1234.0),
            ("1,234,567", 1_234_567.0),
            ("1 234,50 €", 1234.5),
            ("12,5 %", 12.5),
            ("0,125", 0.125),
            ("$1.25", 1.25),
            ("-1,234", -1234.0),
        ] {
            assert_eq!(number(words), Some(n), "{words}");
        }
        for words in ["", "-", "Q1", "2024-01", "12 kg", "1/2", "%", "1.2,3.4,5"] {
            assert_eq!(number(words), None, "{words}");
        }
    }

    #[test]
    fn numbers_are_written_short_and_with_their_unit() {
        let write = |n, places, short| {
            Format {
                places,
                short,
                before: "$",
                after: "",
            }
            .write(n)
        };
        assert_eq!(write(1234567.0, None, false), "$1,234,567");
        assert_eq!(write(1234567.0, None, true), "$1.23M");
        assert_eq!(write(9999.5, Some(1), true), "$9,999.5");
        assert_eq!(write(-12000.0, None, true), "−$12K");
        assert_eq!(write(-0.001, None, true), "$0");
        assert_eq!(write(100.0, Some(0), false), "$100");
    }

    #[test]
    fn tables_come_over_with_their_breaks_and_quotes() {
        assert_eq!(tabbed("no table"), None);
        assert_eq!(
            tabbed("a\tb\r\n1\t2\r\n").unwrap(),
            [["a", "b"], ["1", "2"]]
        );
        assert_eq!(
            tabbed("\"two\nlines\"\t\"say \"\"hi\"\"\"\nx\t").unwrap(),
            [["two\nlines", "say \"hi\""], ["x", ""]]
        );
        // Inches are no quotes.
        assert_eq!(tabbed("5\"\t6\"").unwrap(), [["5\"", "6\""]]);
        assert_eq!(tabbed("\"a\"b\tc").unwrap(), [["\"a\"b", "c"]]);
    }
}
