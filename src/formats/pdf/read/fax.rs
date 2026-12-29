//! Pages as a fax machine sends them: black and white in runs, each row told by the one above.

use std::collections::HashMap;
use std::sync::OnceLock;

/// The codes for runs of 0 to 63, and then for every 64 up to 1728.
#[rustfmt::skip]
const WHITE: &str = "\
    00110101 000111 0111 1000 1011 1100 1110 1111 10011 10100 00111 01000 001000 000011 110100 \
    110101 101010 101011 0100111 0001100 0001000 0010111 0000011 0000100 0101000 0101011 \
    0010011 0100100 0011000 00000010 00000011 00011010 00011011 00010010 00010011 00010100 \
    00010101 00010110 00010111 00101000 00101001 00101010 00101011 00101100 00101101 00000100 \
    00000101 00001010 00001011 01010010 01010011 01010100 01010101 00100100 00100101 01011000 \
    01011001 01011010 01011011 01001010 01001011 00110010 00110011 00110100 11011 10010 010111 \
    0110111 00110110 00110111 01100100 01100101 01101000 01100111 011001100 011001101 \
    011010010 011010011 011010100 011010101 011010110 011010111 011011000 011011001 011011010 \
    011011011 010011000 010011001 010011010 011000 010011011";
#[rustfmt::skip]
const BLACK: &str = "\
    0000110111 010 11 10 011 0011 0010 00011 000101 000100 0000100 0000101 0000111 00000100 \
    00000111 000011000 0000010111 0000011000 0000001000 00001100111 00001101000 00001101100 \
    00000110111 00000101000 00000010111 00000011000 000011001010 000011001011 000011001100 \
    000011001101 000001101000 000001101001 000001101010 000001101011 000011010010 000011010011 \
    000011010100 000011010101 000011010110 000011010111 000001101100 000001101101 000011011010 \
    000011011011 000001010100 000001010101 000001010110 000001010111 000001100100 000001100101 \
    000001010010 000001010011 000000100100 000000110111 000000111000 000000100111 000000101000 \
    000001011000 000001011001 000000101011 000000101100 000001011010 000001100110 000001100111 \
    0000001111 000011001000 000011001001 000001011011 000000110011 000000110100 000000110101 \
    0000001101100 0000001101101 0000001001010 0000001001011 0000001001100 0000001001101 \
    0000001110010 0000001110011 0000001110100 0000001110101 0000001110110 0000001110111 \
    0000001010010 0000001010011 0000001010100 0000001010101 0000001011010 0000001011011 \
    0000001100100 0000001100101";
/// For 1792 and every 64 after that, in both colours.
#[rustfmt::skip]
const LONG: &str = "\
    00000001000 00000001100 00000001101 000000010010 000000010011 000000010100 000000010101 \
    000000010110 000000010111 000000011100 000000011101 000000011110 000000011111";

type Codes = HashMap<(u32, u32), usize>;

fn codes() -> &'static [Codes; 2] {
    static CODES: OnceLock<[Codes; 2]> = OnceLock::new();
    CODES.get_or_init(|| {
        [WHITE, BLACK].map(|own| {
            let all = own.split_whitespace().chain(LONG.split_whitespace());
            let run = |i: usize| if i < 64 { i } else { (i - 63) * 64 };
            all.enumerate()
                .map(|(i, code)| {
                    let bits = code.bytes().fold(0, |v, b| v << 1 | u32::from(b - b'0'));
                    ((code.len() as u32, bits), run(i))
                })
                .collect()
        })
    })
}

#[derive(Clone, Copy)]
pub struct Settings {
    /// Below zero every row is told by the one above, at zero none, and above that some.
    pub kind: i64,
    pub wide: usize,
    /// Zero if it is not known.
    pub tall: usize,
    pub whole_bytes: bool,
    /// Whether black is one instead of zero.
    pub black_is_one: bool,
}

struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn peek(&self, count: usize) -> Option<u32> {
        (self.at < self.bytes.len() * 8).then(|| {
            (self.at..self.at + count).fold(0, |v, i| {
                let byte = self.bytes.get(i / 8).copied().unwrap_or(0);
                v << 1 | u32::from(byte >> (7 - i % 8) & 1)
            })
        })
    }

    fn take(&mut self, code: u32, count: usize) -> bool {
        let same = self.peek(count) == Some(code);
        if same {
            self.at += count;
        }
        same
    }

    fn run(&mut self, black: bool) -> Option<usize> {
        let codes = &codes()[usize::from(black)];
        let mut sum = 0;
        loop {
            let (long, run) = (2..=13).find_map(|long| {
                let run = codes.get(&(long, self.peek(long as usize)?))?;
                Some((long, *run))
            })?;
            self.at += long as usize;
            sum += run;
            if run < 64 {
                return Some(sum);
            }
        }
    }
}

/// Unpacks to one bit for each dot. What comes before a mistake is kept, and white after it.
pub fn unpack(bytes: &[u8], settings: &Settings, most: usize) -> Vec<u8> {
    let Settings { wide, tall, .. } = *settings;
    let row = wide.div_ceil(8);
    let rows = if tall > 0 { tall } else { usize::MAX };
    let rows = rows.min(most / row.max(1));
    let mut bits = Bits { bytes, at: 0 };
    let mut out = Vec::new();
    // Where the colour changes in the row above, from white on.
    let mut above: Vec<usize> = Vec::new();
    for _ in 0..rows {
        let Some(own) = line(&mut bits, &above, settings) else {
            break;
        };
        let from = out.len();
        out.resize(from + row, 0);
        for pair in own.chunks(2) {
            for x in pair[0]..pair.get(1).copied().unwrap_or(wide).min(wide) {
                out[from + x / 8] |= 0x80 >> (x % 8);
            }
        }
        above = own;
    }
    if tall > 0 {
        out.resize(rows * row, 0);
    }
    if !settings.black_is_one {
        out.iter_mut().for_each(|b| *b = !*b);
    }
    out
}

fn line(bits: &mut Bits, above: &[usize], settings: &Settings) -> Option<Vec<usize>> {
    let wide = settings.wide;
    if settings.whole_bytes {
        bits.at = bits.at.next_multiple_of(8);
    }
    let mut told = settings.kind < 0;
    if settings.kind >= 0 {
        // Rows may begin with a mark, with zeros before it to fill up.
        let start = bits.at;
        while bits.peek(12) == Some(0) {
            bits.at += 1;
        }
        let marked = bits.take(1, 12);
        if !marked {
            bits.at = start;
        }
        if settings.kind > 0 {
            told = bits.peek(1)? == 0;
            bits.at += 1;
        }
        // Several marks in a row are the end.
        if marked && bits.peek(12) == Some(1) {
            return None;
        }
    } else if bits.peek(24) == Some(0x00_1001) {
        return None;
    }
    bits.peek(1)?;
    let mut own = Vec::new();
    let (mut at, mut black) = (0, false);
    let mut started = false;
    if !told {
        while at < wide {
            at += bits.run(black)?;
            own.push(at.min(wide));
            black = !black;
        }
        return Some(own);
    }
    while at < wide {
        // The next change above, to the colour that is not ours.
        let i = if started {
            above.partition_point(|x| *x <= at)
        } else {
            0
        };
        let i = i + usize::from((i % 2 == 1) != black);
        let change = |i: usize| above.get(i).copied().unwrap_or(wide);
        let shifts = [
            (1, 1, 0i64),
            (0b011, 3, 1),
            (0b010, 3, -1),
            (0b0000_11, 6, 2),
            (0b0000_10, 6, -2),
            (0b0000_011, 7, 3),
            (0b0000_010, 7, -3),
        ];
        if let Some((.., by)) = shifts
            .iter()
            .find(|(code, long, _)| bits.take(*code, *long))
        {
            let to = change(i) as i64 + by;
            at = usize::try_from(to).ok().filter(|to| *to >= at)?.min(wide);
            own.push(at);
            black = !black;
        } else if bits.take(0b001, 3) {
            for _ in 0..2 {
                at = (at + bits.run(black)?).min(wide);
                own.push(at);
                black = !black;
            }
        } else if bits.take(0b0001, 4) {
            at = change(i + 1);
        } else {
            return None;
        }
        started = true;
    }
    Some(own)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_come_out_as_they_went_in() {
        // Two rows of 16 dots: 3 white, 5 black and 8 white, then the same moved by one.
        let bits = "001 1000 0011 1 011 011 1 000000000001000000000001";
        let bits: Vec<u8> = bits
            .bytes()
            .filter(|b| *b != b' ')
            .map(|b| b - b'0')
            .collect();
        let bytes: Vec<u8> = bits
            .chunks(8)
            .map(|byte| (0..8).fold(0, |v, i| v << 1 | byte.get(i).copied().unwrap_or(0)))
            .collect();
        let settings = Settings {
            kind: -1,
            wide: 16,
            tall: 0,
            whole_bytes: false,
            black_is_one: true,
        };
        let out = unpack(&bytes, &settings, 1 << 20);
        assert_eq!(out, [0b0001_1111, 0, 0b0000_1111, 0b1000_0000]);
        // Whatever it is given, it ends.
        for seed in 0..200u32 {
            let noise: Vec<u8> = (0..300u32)
                .map(|i| (i.wrapping_mul(2_654_435_761).wrapping_add(seed * 977) >> 11) as u8)
                .collect();
            for kind in [-1, 0, 1] {
                unpack(&noise, &Settings { kind, ..settings }, 1 << 16);
            }
        }
    }
}
