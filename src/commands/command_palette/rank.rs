//! How well a name answers what was typed: whole words first, then their beginnings, then what
//! was probably meant.

/// What matched, and how well. More is better.
#[derive(Debug, Default, PartialEq)]
pub struct Match {
    pub score: f32,
    /// The bytes of the name that did.
    pub marks: Vec<(usize, usize)>,
    /// Whether every word is there as it was typed, rather than guessed.
    pub sure: bool,
}

/// One typed word's best place.
struct Hit {
    score: f32,
    /// Letters of the name, by their places.
    letters: Vec<usize>,
    sure: bool,
}

fn lower(letter: char) -> char {
    letter.to_lowercase().next().unwrap_or(letter)
}

/// Where the words of a text begin and end.
fn words(letters: &[char]) -> Vec<(usize, usize)> {
    let mut all = Vec::new();
    let mut from = None;
    for (i, letter) in letters.iter().chain([&' ']).enumerate() {
        match (letter.is_alphanumeric(), from) {
            (true, None) => from = Some(i),
            (false, Some(start)) => {
                all.push((start, i));
                from = None;
            }
            _ => {}
        }
    }
    all
}

/// The fewest letters to change, add, drop or swap until `typed` begins `word`, and how many
/// letters of it that takes.
fn slips(typed: &[char], word: &[char]) -> (usize, usize) {
    let mut rows = vec![(0..=word.len()).collect::<Vec<_>>()];
    for (i, a) in typed.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, b) in word.iter().enumerate() {
            let swap = i > 0 && j > 0 && typed[i - 1] == *b && word[j - 1] == *a;
            let mut least = (rows[i][j] + usize::from(a != b))
                .min(rows[i][j + 1] + 1)
                .min(row[j] + 1);
            if swap {
                least = least.min(rows[i - 1][j - 1] + 1);
            }
            row.push(least);
        }
        rows.push(row);
    }
    let last = rows[typed.len()].iter().enumerate();
    // As many letters as were typed, where it makes no difference.
    let best = last.min_by_key(|(j, n)| (**n, j.abs_diff(typed.len())));
    best.map_or((typed.len(), 0), |(j, n)| (*n, j))
}

fn find(typed: &[char], name: &[char], places: &[(usize, usize)], more: &[char]) -> Option<Hit> {
    let n = typed.len();
    let mut best: Option<Hit> = None;
    let mut offer = |score: f32, letters: Vec<usize>, sure: bool| {
        if best.as_ref().is_none_or(|b| score > b.score) {
            best = Some(Hit {
                score,
                letters,
                sure,
            });
        }
    };
    for &(from, to) in places {
        let word = &name[from..to];
        let share = n as f32 / word.len() as f32;
        if word == typed {
            offer(100.0, (from..to).collect(), true);
        } else if word.starts_with(typed) {
            offer(86.0 + 10.0 * share, (from..from + n).collect(), true);
        } else if let Some(at) = (n > 1)
            .then(|| word.windows(n).position(|part| part == typed))
            .flatten()
        {
            let at = from + at;
            offer(60.0 + 10.0 * share, (at..at + n).collect(), true);
        } else if n > 2 {
            let (off, used) = slips(typed, word);
            if off <= if n < 6 { 1 } else { 2 } {
                let first = if word[0] == typed[0] { 0.0 } else { 8.0 };
                let score = 62.0 - 12.0 * off as f32 - first + 4.0 * share.min(1.0);
                offer(score, (from..from + used).collect(), false);
            }
        }
    }
    if n > 1 {
        // Words typed as one, and first letters.
        for i in 0..places.len() {
            let run: Vec<usize> = places[i..].iter().flat_map(|(a, b)| *a..*b).collect();
            if run.len() >= n && run.iter().zip(typed).all(|(at, t)| name[*at] == *t) {
                offer(84.0, run[..n].to_vec(), true);
            }
        }
        if places.len() >= n
            && places
                .iter()
                .zip(typed)
                .all(|((from, _), t)| name[*from] == *t)
        {
            offer(
                72.0,
                places[..n].iter().map(|(from, _)| *from).collect(),
                true,
            );
        }
        // The letters in their order, from the beginning of a word.
        for &(from, _) in places {
            let mut left = typed.iter().peekable();
            let run: Vec<usize> = (from..name.len())
                .filter(|i| left.next_if(|t| **t == name[*i]).is_some())
                .collect();
            if left.peek().is_none() && run[0] == from {
                let span = (run[n - 1] - from + 1) as f32;
                offer(28.0 + 14.0 * n as f32 / span, run, false);
            }
        }
    }
    for (from, to) in words(more) {
        let word = &more[from..to];
        let number = word == typed && typed.iter().all(char::is_ascii_digit);
        if number {
            offer(95.0, Vec::new(), true);
        } else if word.starts_with(typed) {
            offer(36.0, Vec::new(), true);
        }
    }
    best
}

/// How `name` answers `typed`. `more` are words it is also found by, for less.
pub fn rank(typed: &str, name: &str, more: &str) -> Option<Match> {
    let bytes: Vec<(usize, char)> = name.char_indices().collect();
    let letters: Vec<char> = bytes.iter().map(|(_, letter)| lower(*letter)).collect();
    let more: Vec<char> = more.chars().map(lower).collect();
    let places = words(&letters);
    let typed: Vec<char> = typed.chars().map(lower).collect();
    let asked = typed
        .split(|letter| letter.is_whitespace())
        .filter(|word| !word.is_empty());
    let mut found = Match {
        sure: true,
        ..Match::default()
    };
    let mut lit = vec![false; letters.len()];
    let mut count = 0;
    for word in asked {
        let hit = find(word, &letters, &places, &more)?;
        found.score += hit.score;
        found.sure &= hit.sure;
        for at in hit.letters {
            lit[at] = true;
        }
        count += 1;
    }
    if count == 0 {
        return None;
    }
    found.score /= count as f32;
    let share = lit.iter().filter(|lit| **lit).count() as f32 / letters.len().max(1) as f32;
    found.score += 12.0 * share;
    if letters.starts_with(&typed) {
        found.score += 8.0;
    }
    for (i, (at, letter)) in bytes.iter().enumerate().filter(|(i, _)| lit[*i]) {
        let end = at + letter.len_utf8();
        match found.marks.last_mut() {
            Some(last) if i > 0 && last.1 == *at => last.1 = end,
            _ => found.marks.push((*at, end)),
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first<'a>(typed: &str, names: &[&'a str]) -> Option<&'a str> {
        let score = |name: &str| rank(typed, name, "").map(|m| m.score);
        let mut found: Vec<_> = names
            .iter()
            .filter_map(|name| Some((score(name)?, *name)))
            .collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.first().map(|(_, name)| *name)
    }

    #[test]
    fn slips_and_parts_of_words_still_find_the_right_one() {
        let names = [
            "Undo",
            "Ungroup",
            "Zoom in",
            "Zoom out",
            "Zoom to fit",
            "Eraser",
            "Pencil",
            "Bring to front",
            "Duplicate",
        ];
        for (typed, name) in [
            ("undo", "Undo"),
            ("udno", "Undo"),
            ("ersaer", "Eraser"),
            ("pencl", "Pencil"),
            ("dup", "Duplicate"),
            ("dulpicate", "Duplicate"),
            ("ztf", "Zoom to fit"),
            ("zoomout", "Zoom out"),
            ("fit", "Zoom to fit"),
            ("front bring", "Bring to front"),
            ("group", "Ungroup"),
        ] {
            assert_eq!(first(typed, &names), Some(name), "{typed}");
        }
        assert_eq!(first("xyzzy", &names), None);
    }

    #[test]
    fn a_whole_word_beats_its_beginning_and_both_beat_a_guess() {
        let score = |typed: &str, name: &str| rank(typed, name, "").unwrap().score;
        assert!(score("text", "Text") > score("text", "Texture"));
        assert!(score("text", "Texture") > score("texp", "Text"));
        assert!(!rank("texp", "Text", "").unwrap().sure);
    }

    #[test]
    fn the_letters_that_matched_are_marked_whatever_their_size() {
        let marks = |typed: &str, name: &str| rank(typed, name, "").unwrap().marks;
        assert_eq!(marks("to zo", "Zoom to fit"), [(0, 2), (5, 7)]);
        assert_eq!(marks("éco", "École"), [(0, 4)]);
        assert_eq!(rank("4", "Sketches", "page 4").unwrap().marks, []);
    }
}
