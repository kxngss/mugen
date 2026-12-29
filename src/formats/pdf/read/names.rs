//! What the letters in fonts are called, and the usual ways to number them.

use std::collections::HashMap;
use std::sync::OnceLock;

/// The names of letters and the letters. Those that are their own name are left out.
#[rustfmt::skip]
const NAMES: &str = "\
    exclam ! quotedbl \" numbersign # dollar $ percent % ampersand & quotesingle ' parenleft ( \
    parenright ) asterisk * plus + comma , hyphen - period . slash / zero 0 one 1 two 2 three 3 \
    four 4 five 5 six 6 seven 7 eight 8 nine 9 colon : semicolon ; less < equal = greater > \
    question ? at @ bracketleft [ backslash \\ bracketright ] asciicircum ^ underscore _ grave ` \
    braceleft { bar | braceright } asciitilde ~ exclamdown ¡ cent ¢ sterling £ currency ¤ yen ¥ \
    brokenbar ¦ section § dieresis ¨ copyright © ordfeminine ª guillemotleft « logicalnot ¬ \
    registered ® macron ¯ degree ° plusminus ± twosuperior ² threesuperior ³ acute ´ mu µ \
    paragraph ¶ periodcentered · cedilla ¸ onesuperior ¹ ordmasculine º guillemotright » \
    onequarter ¼ onehalf ½ threequarters ¾ questiondown ¿ AE Æ Eth Ð multiply × Oslash Ø Thorn Þ \
    germandbls ß ae æ eth ð divide ÷ oslash ø thorn þ Dcroat Đ dcroat đ Hbar Ħ hbar ħ dotlessi ı \
    IJ Ĳ ij ĳ kgreenlandic ĸ Lslash Ł lslash ł napostrophe ŉ Eng Ŋ eng ŋ OE Œ oe œ Tbar Ŧ tbar ŧ \
    longs ſ florin ƒ Agrave À Aacute Á Acircumflex Â Atilde Ã Adieresis Ä Aring Å Ccedilla Ç \
    Egrave È Eacute É Ecircumflex Ê Edieresis Ë Igrave Ì Iacute Í Icircumflex Î Idieresis Ï \
    Ntilde Ñ Ograve Ò Oacute Ó Ocircumflex Ô Otilde Õ Odieresis Ö Ugrave Ù Uacute Ú Ucircumflex \
    Û Udieresis Ü Yacute Ý agrave à aacute á acircumflex â atilde ã adieresis ä aring å ccedilla \
    ç egrave è eacute é ecircumflex ê edieresis ë igrave ì iacute í icircumflex î idieresis ï \
    ntilde ñ ograve ò oacute ó ocircumflex ô otilde õ odieresis ö ugrave ù uacute ú ucircumflex \
    û udieresis ü yacute ý ydieresis ÿ Amacron Ā amacron ā Abreve Ă abreve ă Aogonek Ą aogonek ą \
    Cacute Ć cacute ć Ccircumflex Ĉ ccircumflex ĉ Cdotaccent Ċ cdotaccent ċ Ccaron Č ccaron č \
    Dcaron Ď dcaron ď Emacron Ē emacron ē Ebreve Ĕ ebreve ĕ Edotaccent Ė edotaccent ė Eogonek Ę \
    eogonek ę Ecaron Ě ecaron ě Gcircumflex Ĝ gcircumflex ĝ Gbreve Ğ gbreve ğ Gdotaccent Ġ \
    gdotaccent ġ Gcommaaccent Ģ gcommaaccent ģ Hcircumflex Ĥ hcircumflex ĥ Itilde Ĩ itilde ĩ \
    Imacron Ī imacron ī Ibreve Ĭ ibreve ĭ Iogonek Į iogonek į Idotaccent İ Jcircumflex Ĵ \
    jcircumflex ĵ Kcommaaccent Ķ kcommaaccent ķ Lacute Ĺ lacute ĺ Lcommaaccent Ļ lcommaaccent ļ \
    Lcaron Ľ lcaron ľ Nacute Ń nacute ń Ncommaaccent Ņ ncommaaccent ņ Ncaron Ň ncaron ň Omacron \
    Ō omacron ō Obreve Ŏ obreve ŏ Ohungarumlaut Ő ohungarumlaut ő Racute Ŕ racute ŕ Rcommaaccent \
    Ŗ rcommaaccent ŗ Rcaron Ř rcaron ř Sacute Ś sacute ś Scircumflex Ŝ scircumflex ŝ Scedilla Ş \
    scedilla ş Scaron Š scaron š Tcedilla Ţ tcedilla ţ Tcaron Ť tcaron ť Utilde Ũ utilde ũ \
    Umacron Ū umacron ū Ubreve Ŭ ubreve ŭ Uring Ů uring ů Uhungarumlaut Ű uhungarumlaut ű \
    Uogonek Ų uogonek ų Wcircumflex Ŵ wcircumflex ŵ Ycircumflex Ŷ ycircumflex ŷ Ydieresis Ÿ \
    Zacute Ź zacute ź Zdotaccent Ż zdotaccent ż Zcaron Ž zcaron ž Scommaaccent Ș scommaaccent ș \
    circumflex ˆ caron ˇ breve ˘ dotaccent ˙ ring ˚ ogonek ˛ tilde ˜ hungarumlaut ˝ endash – \
    emdash — quoteleft ‘ quoteright ’ quotesinglbase ‚ quotedblleft “ quotedblright ” \
    quotedblbase „ dagger † daggerdbl ‡ bullet • ellipsis … perthousand ‰ guilsinglleft ‹ \
    guilsinglright › fraction ⁄ Euro € trademark ™ minus − fi ﬁ fl ﬂ ff ﬀ ffi ﬃ ffl ﬄ Alpha Α \
    alpha α Beta Β beta β Gamma Γ gamma γ Delta Δ increment ∆ delta δ Epsilon Ε epsilon ε Zeta Ζ zeta ζ Eta \
    Η eta η Theta Θ theta θ Iota Ι iota ι Kappa Κ kappa κ Lambda Λ lambda λ Mu Μ Nu Ν nu ν Xi Ξ \
    xi ξ Omicron Ο omicron ο Pi Π pi π Rho Ρ rho ρ Sigma Σ sigma σ Tau Τ tau τ Upsilon Υ upsilon \
    υ Phi Φ phi φ Chi Χ chi χ Psi Ψ psi ψ Omega Ω omega ω sigma1 ς theta1 ϑ phi1 ϕ omega1 ϖ \
    Upsilon1 ϒ epsilon1 ϵ partialdiff ∂ summation ∑ product ∏ radical √ infinity ∞ integral ∫ \
    approxequal ≈ notequal ≠ lessequal ≤ greaterequal ≥ lozenge ◊ arrowleft ← arrowright → \
    arrowup ↑ arrowdown ↓ arrowboth ↔ arrowdblleft ⇐ arrowdblright ⇒ arrowdblup ⇑ arrowdbldown ⇓ \
    arrowdblboth ⇔ universal ∀ existential ∃ element ∈ notelement ∉ suchthat ∋ logicaland ∧ \
    logicalor ∨ intersection ∩ union ∪ propersubset ⊂ propersuperset ⊃ reflexsubset ⊆ \
    reflexsuperset ⊇ notsubset ⊄ emptyset ∅ gradient ∇ proportional ∝ similar ∼ congruent ≅ \
    equivalence ≡ perpendicular ⊥ therefore ∴ circleplus ⊕ circlemultiply ⊗ asteriskmath ∗ \
    dotmath ⋅ angle ∠ aleph ℵ weierstrass ℘ Ifraktur ℑ Rfraktur ℜ minute ′ second ″ \
    carriagereturn ↵ club ♣ diamond ♦ heart ♥ spade ♠ filledbox ■ H22073 □ triagup ▲ triagdn ▼ \
    H18533 ● circle ○ prime ′ estimated ℮";

/// From 0xA1 on.
const STANDARD: &str =
    "¡¢£⁄¥ƒ§¤'“«‹›ﬁﬂ –†‡· ¶•‚„”»…‰ ¿ `´ˆ˜¯˘˙¨ ˚¸ ˝˛ˇ—                Æ ª    ŁØŒº     æ   ı  łøœß";
/// From 0x80 to 0x9F.
const WINDOWS: &str = "€•‚ƒ„…†‡ˆ‰Š‹Œ•Ž••‘’“”•–—˜™š›œ•žŸ";
/// From 0x80 on.
const MAC: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»… ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";
/// From 0x21 to 0x7E, and from 0xA0 on.
const SYMBOL: [&str; 2] = [
    "!∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_‾αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼",
    "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓◊〈®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪ 〉∫⌠⎮⌡⎞⎟⎠⎤⎥⎦⎫⎬⎭",
];
/// What fonts of the kind called CFF need not name themselves: after the letters of the standard
/// way these, and after them the accented ones.
const MORE: &str =
    "¹¬µ™Ð½±Þ¼÷¦°þ¾²®−ð×³©ÁÂÄÀÅÃÇÉÊËÈÍÎÏÌÑÓÔÖÒÕŠÚÛÜÙÝŸŽáâäàåãçéêëèíîïìñóôöòõšúûüùýÿž";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Standard,
    Windows,
    Mac,
    Symbol,
    Dingbats,
}

impl Way {
    pub fn letter(self, code: u8) -> Option<char> {
        let from = |all: &str, first: u8| {
            let found = all.chars().nth(usize::from(code.checked_sub(first)?));
            found.filter(|c| *c != ' ')
        };
        if code == b' ' {
            return Some(' ');
        }
        match self {
            Self::Symbol if code >= 0xA0 => from(SYMBOL[1], 0xA0),
            Self::Symbol => from(SYMBOL[0], 0x21),
            Self::Dingbats => dingbat(code),
            Self::Standard if code == b'\'' => Some('’'),
            Self::Standard if code == b'`' => Some('‘'),
            _ if code < 0x20 => None,
            _ if code < 0x7F => Some(char::from(code)),
            Self::Standard => from(STANDARD, 0xA1),
            Self::Windows if code == 0x7F => Some('•'),
            Self::Windows if code < 0xA0 => from(WINDOWS, 0x80),
            Self::Windows => Some(match code {
                0xA0 => ' ',
                0xAD => '-',
                _ => char::from(code),
            }),
            Self::Mac if code == 0xCA => Some(' '),
            Self::Mac => from(MAC, 0x80),
        }
    }
}

fn dingbat(code: u8) -> Option<char> {
    let far = u32::from(code);
    char::from_u32(match code {
        0x25 => 0x260E,
        0x2A => 0x261B,
        0x2B => 0x261E,
        0x48 => 0x2605,
        0x6C => 0x25CF,
        0x6E => 0x25A0,
        0x73 => 0x25B2,
        0x74 => 0x25BC,
        0x75 => 0x25C6,
        0x77 => 0x25D7,
        0x21..=0x7E => 0x2701 + far - 0x21,
        0xA1..=0xA7 => 0x2761 + far - 0xA1,
        0xA8 => 0x2663,
        0xA9 => 0x2666,
        0xAA => 0x2665,
        0xAB => 0x2660,
        0xAC..=0xB5 => 0x2460 + far - 0xAC,
        0xB6..=0xD4 => 0x2776 + far - 0xB6,
        0xD5 => 0x2192,
        0xD6 => 0x2194,
        0xD7 => 0x2195,
        0xD8..=0xEF | 0xF1..=0xFE => 0x2798 + far - 0xD8,
        _ => return None,
    })
}

fn tables() -> &'static (HashMap<&'static str, char>, HashMap<char, &'static str>) {
    static TABLES: OnceLock<(HashMap<&str, char>, HashMap<char, &str>)> = OnceLock::new();
    TABLES.get_or_init(|| {
        let words: Vec<&str> = NAMES.split_whitespace().collect();
        let (mut letters, mut names) = (HashMap::new(), HashMap::new());
        let pairs = words
            .chunks_exact(2)
            .filter_map(|pair| Some((pair[0], pair[1].chars().next()?)));
        for (name, letter) in [("space", ' '), ("nbspace", ' ')].into_iter().chain(pairs) {
            letters.insert(name, letter);
            names.entry(letter).or_insert(name);
        }
        (letters, names)
    })
}

/// What a letter is called.
pub fn name(letter: char) -> Option<String> {
    if letter.is_ascii_alphabetic() {
        return Some(letter.into());
    }
    tables().1.get(&letter).map(|name| (*name).to_owned())
}

/// What a name stands for: a letter, or several that are drawn as one.
pub fn letters(name: &str) -> Option<String> {
    let hex = |digits: &str| {
        let code = u32::from_str_radix(digits, 16).ok()?;
        char::from_u32(code).filter(|c| !c.is_control())
    };
    // What follows a dot only says which drawing of the letter it is.
    let name = name.split('.').next().filter(|name| !name.is_empty())?;
    if name.contains('_') {
        return name.split('_').map(letters).collect();
    }
    let mut chars = name.chars();
    if let (Some(only), None) = (chars.next(), chars.next())
        && only.is_ascii_alphabetic()
    {
        return Some(only.into());
    }
    if let Some(letter) = tables().0.get(name) {
        return Some((*letter).into());
    }
    if let Some(digits) = name.strip_prefix("uni")
        && digits.len() >= 4
        && digits.len() % 4 == 0
        && digits.is_ascii()
    {
        let parts = digits.as_bytes().chunks(4);
        return parts
            .map(|part| hex(std::str::from_utf8(part).ok()?))
            .collect();
    }
    let digits = name.strip_prefix('u')?;
    (4..=6)
        .contains(&digits.len())
        .then(|| hex(digits).map(String::from))?
}

/// The name behind one of the numbers every CFF font knows.
pub fn standard(number: usize) -> Option<String> {
    let letter = match number {
        0 => return Some(".notdef".into()),
        1..=149 => {
            let mut all = (0..=255).filter_map(|code| Way::Standard.letter(code));
            all.nth(number - 1)
        }
        _ => MORE.chars().nth(number - 150),
    };
    name(letter?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_names_lead_to_each_other() {
        assert_eq!(letters("Aacute").as_deref(), Some("Á"));
        assert_eq!(letters("f_i.alt").as_deref(), Some("fi"));
        assert_eq!(letters("uni00410042").as_deref(), Some("AB"));
        assert_eq!(letters("u1F600").as_deref(), Some("😀"));
        assert_eq!(letters("g17"), None);
        assert_eq!(name('é').as_deref(), Some("eacute"));
        for (number, wanted) in [
            (1, "space"),
            (95, "asciitilde"),
            (96, "exclamdown"),
            (149, "germandbls"),
            (150, "onesuperior"),
            (171, "Aacute"),
            (200, "aacute"),
            (228, "zcaron"),
        ] {
            assert_eq!(standard(number).as_deref(), Some(wanted));
        }
        for way in [Way::Standard, Way::Windows, Way::Mac] {
            for code in 0x20..=255 {
                if let Some(letter) = way.letter(code) {
                    let name = name(letter).unwrap_or_else(|| panic!("{letter} in {way:?}"));
                    assert!(letters(&name).is_some(), "{name}");
                }
            }
        }
    }

    #[test]
    fn the_usual_ways_number_as_they_should() {
        assert_eq!(Way::Windows.letter(0x80), Some('€'));
        assert_eq!(Way::Windows.letter(0x9F), Some('Ÿ'));
        assert_eq!(Way::Windows.letter(0xFC), Some('ü'));
        assert_eq!(Way::Mac.letter(0x9F), Some('ü'));
        assert_eq!(Way::Mac.letter(0xFF), Some('ˇ'));
        assert_eq!(Way::Mac.letter(0xDE), Some('ﬁ'));
        assert_eq!(Way::Standard.letter(0xAE), Some('ﬁ'));
        assert_eq!(Way::Standard.letter(0xFB), Some('ß'));
        assert_eq!(Way::Symbol.letter(0x61), Some('α'));
        assert_eq!(Way::Symbol.letter(0xB7), Some('•'));
        assert_eq!(Way::Symbol.letter(0xFE), Some('⎭'));
        assert_eq!(Way::Dingbats.letter(0x21), Some('✁'));
        assert_eq!(Way::Dingbats.letter(0xFE), Some('➾'));
    }
}
