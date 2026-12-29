//! Picking values out of JSON that may hold anything, and the keys and addresses that Excalidraw
//! and tldraw files use.

use super::{Kind, Refused};
use rune::rune_json::{Value, parse_owned};

pub type P = [f64; 2];

/// Farther out than this nothing is taken for real.
const FAR: f64 = 1e8;

pub fn parse(bytes: &[u8], kind: Kind) -> Result<Value, Refused> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Err(Refused::Empty);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Refused::Not(kind))?;
    if !text.trim_start().starts_with('{') {
        return Err(Refused::Not(kind));
    }
    parse_owned(text).map_err(|_| Refused::Damaged)
}

/// A number that can be worked with, or none.
pub fn finite(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.abs() <= FAR)
}

pub fn number(from: &Value, key: &str) -> Option<f64> {
    finite(from.get(key)?)
}

pub fn num(from: &Value, key: &str, usual: f64) -> f64 {
    number(from, key).unwrap_or(usual)
}

pub fn words<'a>(from: &'a Value, key: &str) -> &'a str {
    from.get(key).and_then(Value::as_str).unwrap_or_default()
}

pub fn flag(from: &Value, key: &str) -> bool {
    from.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// What is under a key, or nothing in it.
pub fn within<'a>(from: &'a Value, key: &str) -> &'a Value {
    static NOTHING: Value = Value::Null;
    from.get(key).unwrap_or(&NOTHING)
}

/// A point written as `[x, y]` or `{"x": x, "y": y}`.
pub fn point(from: &Value) -> Option<P> {
    match from.as_array() {
        Some([x, y, ..]) => Some([finite(x)?, finite(y)?]),
        Some(_) => None,
        None => Some([number(from, "x")?, number(from, "y")?]),
    }
}

/// The key of the `n`th thing in a list both programs order by: letters that sort like numbers.
pub fn index(n: usize) -> String {
    const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let (mut n, mut length) = (n, 1);
    while n >= 62usize.pow(length) {
        n -= 62usize.pow(length);
        length += 1;
    }
    // The first letter says how many digits follow.
    let mut key = char::from(b'a' + length as u8 - 1).to_string();
    for place in (0..length).rev() {
        key.push(char::from(DIGITS[n / 62usize.pow(place) % 62]));
    }
    key
}

/// The bytes and the type in a `data:` address.
pub fn data_url(url: &str) -> Option<(Vec<u8>, &str)> {
    let (head, body) = url.strip_prefix("data:")?.split_once(',')?;
    let kind = head.split(';').next().unwrap_or_default();
    let bytes = if head.ends_with(";base64") {
        let clean: String = body.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        let clean = clean.trim_end_matches('=');
        rune_base64::STANDARD_NO_PAD.decode(clean).ok()?
    } else {
        let (mut bytes, mut rest) = (Vec::new(), body.as_bytes());
        while let Some((&first, after)) = rest.split_first() {
            let hex = after.get(..2).and_then(|h| std::str::from_utf8(h).ok());
            match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                Some(byte) if first == b'%' => {
                    bytes.push(byte);
                    rest = &after[2..];
                }
                _ => {
                    bytes.push(first);
                    rest = after;
                }
            }
        }
        bytes
    };
    Some((bytes, kind))
}

/// What kind of picture a file is, by how it begins.
pub fn mime(bytes: &[u8]) -> &'static str {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xff, 0xd8, ..] => "image/jpeg",
        [b'G', b'I', b'F', ..] => "image/gif",
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => "image/webp",
        [b'B', b'M', ..] => "image/bmp",
        _ => "image/svg+xml",
    }
}
