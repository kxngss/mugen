//! Letters that run from the right, which a page has in the order they are seen, and letters that
//! stand for how others look in a word.

/// Arabic letters in the order of their forms from U+FE80, and how many forms each has.
const FORMS: [(char, u8); 36] = [
    ('ء', 1),
    ('آ', 2),
    ('أ', 2),
    ('ؤ', 2),
    ('إ', 2),
    ('ئ', 4),
    ('ا', 2),
    ('ب', 4),
    ('ة', 2),
    ('ت', 4),
    ('ث', 4),
    ('ج', 4),
    ('ح', 4),
    ('خ', 4),
    ('د', 2),
    ('ذ', 2),
    ('ر', 2),
    ('ز', 2),
    ('س', 4),
    ('ش', 4),
    ('ص', 4),
    ('ض', 4),
    ('ط', 4),
    ('ظ', 4),
    ('ع', 4),
    ('غ', 4),
    ('ف', 4),
    ('ق', 4),
    ('ك', 4),
    ('ل', 4),
    ('م', 4),
    ('ن', 4),
    ('ه', 4),
    ('و', 2),
    ('ى', 2),
    ('ي', 4),
];

/// A letter without what it looks like in its word. Joined letters come as they are seen.
pub fn plain(c: char) -> String {
    let joined = match c {
        '\u{FB00}' => "ff",
        '\u{FB01}' => "fi",
        '\u{FB02}' => "fl",
        '\u{FB03}' => "ffi",
        '\u{FB04}' => "ffl",
        '\u{FB05}' | '\u{FB06}' => "st",
        '\u{FEF5}' | '\u{FEF6}' => "آل",
        '\u{FEF7}' | '\u{FEF8}' => "أل",
        '\u{FEF9}' | '\u{FEFA}' => "إل",
        '\u{FEFB}' | '\u{FEFC}' => "ال",
        // A break that is not one, and letters without a width.
        '\u{AD}' => "-",
        '\u{A0}' => " ",
        '\u{200B}' | '\u{FEFF}' => "",
        _ => {
            let mut at = 0xFE80;
            for (letter, forms) in FORMS {
                at += u32::from(forms);
                if (0xFE80..at).contains(&u32::from(c)) {
                    return letter.into();
                }
            }
            return c.into();
        }
    };
    joined.into()
}

pub fn from_right(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}')
        && !c.is_numeric()
}

/// Whether most letters of a text run from the right.
pub fn is_from_right(text: impl Iterator<Item = char>) -> bool {
    let (mut right, mut all) = (0, 0);
    for c in text.filter(|c| c.is_alphabetic()) {
        right += usize::from(from_right(c));
        all += 1;
    }
    right * 2 > all
}

/// Puts what is in the order it is seen from the left into the order it is said, in a text that
/// runs from the right if `main`.
pub fn sort<T>(all: &mut [T], main: bool, letter: impl Fn(&mut T) -> &mut char) {
    if !all.iter_mut().any(|own| from_right(*letter(own))) {
        return;
    }
    let left = |c: char| c.is_alphanumeric() && !from_right(c);
    if main {
        all.reverse();
    }
    let chars: Vec<char> = all.iter_mut().map(|own| *letter(own)).collect();
    // What runs the other way than the line is turned, with what lies within it.
    let other = |c: char| if main { left(c) } else { from_right(c) };
    let strong = |c: char| left(c) || from_right(c);
    let mut at = 0;
    while at < chars.len() {
        if !other(chars[at]) {
            at += 1;
            continue;
        }
        let mut end = at + 1;
        for (i, c) in chars.iter().enumerate().skip(at + 1) {
            if other(*c) {
                end = i + 1;
            } else if strong(*c) {
                break;
            }
        }
        all[at..end].reverse();
        at = end;
    }
    // Brackets are named after the side they open to.
    let chars: Vec<char> = all.iter_mut().map(|own| *letter(own)).collect();
    for (i, own) in all.iter_mut().enumerate() {
        let near = |mut from: Box<dyn Iterator<Item = &char> + '_>| {
            from.find(|c| strong(**c)).copied().map(from_right)
        };
        let before = near(Box::new(chars[..i].iter().rev()));
        let after = near(Box::new(chars[i + 1..].iter()));
        if before.or(after) == Some(true) && after.or(before) == Some(true) {
            let c = letter(own);
            *c = match *c {
                '(' => ')',
                ')' => '(',
                '[' => ']',
                ']' => '[',
                '{' => '}',
                '}' => '{',
                '«' => '»',
                '»' => '«',
                other => other,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_from_the_right_are_put_in_order() {
        let said = |seen: &str| {
            let mut all: Vec<char> = seen
                .chars()
                .flat_map(|c| plain(c).chars().collect::<Vec<_>>())
                .collect();
            let right = is_from_right(all.iter().copied());
            sort(&mut all, right, |c| c);
            all.into_iter().collect::<String>()
        };
        assert_eq!(said("office (ﬁne)"), "office (fine)");
        assert_eq!(said("ﻢﻟﺎﻋ"), "عالم");
        assert_eq!(said("םולש"), "שלום");
        assert_eq!(said("say םלוע םולש twice"), "say שלום עולם twice");
        assert_eq!(said("2024 תנש (םולש)"), "(שלום) שנת 2024");
        assert_eq!(said("ﻻ"), "لا");
    }
}
