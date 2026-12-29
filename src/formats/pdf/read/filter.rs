//! Unpacking the bytes of a stream.

use super::syntax::is_space;

/// Undoes one packing, giving no more than `most` bytes. `None` for one that is not known here.
/// What a damaged stream holds up to the damage is kept.
pub fn unpack(name: &str, bytes: &[u8], most: usize, early: bool) -> Option<Vec<u8>> {
    Some(match name {
        "FlateDecode" | "Fl" => inflate(bytes, most),
        "LZWDecode" | "LZW" => lzw(bytes, most, early),
        "ASCIIHexDecode" | "AHx" => {
            let end = bytes.iter().position(|b| *b == b'>').unwrap_or(bytes.len());
            super::syntax::unhex(&bytes[..end])
        }
        "ASCII85Decode" | "A85" => ascii85(bytes),
        "RunLengthDecode" | "RL" => run_length(bytes, most),
        _ => return None,
    })
}

fn inflate(bytes: &[u8], most: usize) -> Vec<u8> {
    if let Ok(all) = rune_deflate::decompress_zlib_limit(bytes, most) {
        return all;
    }
    // Damaged, cut off, or without the two bytes at the start. What comes out before it breaks
    // is worth having.
    let head = matches!(bytes, [a, b, ..] if a & 15 == 8 && (u32::from(*a) << 8 | u32::from(*b)) % 31 == 0);
    let mut out = Vec::new();
    let _ = rune_deflate::inflate_raw_stream(bytes, if head { 2 } else { 0 }, &mut out, most);
    out
}

fn lzw(bytes: &[u8], most: usize, early: bool) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    // Where in `out` each code was first written, and how long it is.
    let mut table: Vec<(usize, usize)> = Vec::new();
    let (mut bits, mut held, mut wide) = (0u32, 0u32, 9);
    let mut last: Option<(usize, usize)> = None;
    for byte in bytes {
        bits = bits << 8 | u32::from(*byte);
        held += 8;
        if held < wide {
            continue;
        }
        let code = (bits >> (held - wide) & ((1 << wide) - 1)) as usize;
        held -= wide;
        match code {
            256 => {
                table.clear();
                wide = 9;
                last = None;
                continue;
            }
            257 => break,
            _ => {}
        }
        let from = out.len();
        if code < 256 {
            out.push(code as u8);
        } else if let Some(&(at, long)) = table.get(code - 258) {
            out.extend_from_within(at..at + long);
        } else if let Some((at, long)) = last.filter(|_| code == 258 + table.len()) {
            out.extend_from_within(at..at + long);
            out.push(out[at]);
        } else {
            break;
        }
        if let Some((at, long)) = last
            && table.len() < 4096 - 258
        {
            // What came before and the first byte of this, which lie side by side in `out`.
            table.push((at, long + 1));
        }
        last = Some((from, out.len() - from));
        let next = 258 + table.len() + usize::from(last.is_some()) + usize::from(early) - 1;
        wide = match next {
            ..512 => 9,
            512..1024 => 10,
            1024..2048 => 11,
            _ => 12,
        };
        if out.len() >= most {
            break;
        }
    }
    out.truncate(most);
    out
}

fn ascii85(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut group = Vec::with_capacity(5);
    let whole = |group: &[u8]| {
        let digits = (0..5).map(|i| group.get(i).copied().unwrap_or(84));
        digits.fold(0u32, |v, d| v.wrapping_mul(85).wrapping_add(d.into()))
    };
    for b in bytes {
        match b {
            b'z' if group.is_empty() => out.extend([0; 4]),
            b'!'..=b'u' => {
                group.push(b - b'!');
                if group.len() == 5 {
                    out.extend(whole(&group).to_be_bytes());
                    group.clear();
                }
            }
            b'~' => break,
            b if is_space(*b) => {}
            _ => break,
        }
    }
    if group.len() > 1 {
        out.extend(&whole(&group).to_be_bytes()[..group.len() - 1]);
    }
    out
}

fn run_length(bytes: &[u8], most: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(&long) = bytes.get(at) {
        let long = usize::from(long);
        at += 1;
        match long {
            0..=127 => {
                let end = (at + long + 1).min(bytes.len());
                out.extend_from_slice(&bytes[at..end]);
                at = end;
            }
            128 => break,
            _ => {
                let Some(&byte) = bytes.get(at) else { break };
                out.resize(out.len() + 257 - long, byte);
                at += 1;
            }
        }
        if out.len() >= most {
            break;
        }
    }
    out.truncate(most);
    out
}

/// Undoes what was done to rows of numbers to make them pack better.
pub fn unpredicted(bytes: Vec<u8>, kind: usize, parts: usize, bits: usize, wide: usize) -> Vec<u8> {
    let row = (wide.saturating_mul(parts).saturating_mul(bits)).div_ceil(8);
    let step = (parts * bits).div_ceil(8).max(1);
    if kind < 2 || row == 0 || row > 1 << 28 {
        return bytes;
    }
    if kind == 2 {
        let mut bytes = bytes;
        for row in bytes.chunks_mut(row) {
            match bits {
                8 => (step..row.len()).for_each(|i| row[i] = row[i].wrapping_add(row[i - step])),
                16 => {
                    for i in (step..row.len().saturating_sub(1)).step_by(2) {
                        let v = |i: usize| u16::from_be_bytes([row[i], row[i + 1]]);
                        let sum = v(i).wrapping_add(v(i - step)).to_be_bytes();
                        row[i..i + 2].copy_from_slice(&sum);
                    }
                }
                _ => {
                    let mut last = vec![0u8; parts];
                    let mask = (1u8 << bits) - 1;
                    for i in 0..row.len() * 8 / bits {
                        let (at, by) = (i * bits / 8, 8 - bits - i * bits % 8);
                        let v = (row[at] >> by & mask).wrapping_add(last[i % parts]) & mask;
                        last[i % parts] = v;
                        row[at] = row[at] & !(mask << by) | v << by;
                    }
                }
            }
        }
        return bytes;
    }
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut above = vec![0u8; row];
    for line in bytes.chunks(row + 1) {
        let (kind, line) = (line[0], &line[1..]);
        let mut own = line.to_vec();
        own.resize(row, 0);
        for i in 0..row {
            let left = if i < step { 0 } else { own[i - step] };
            let corner = if i < step { 0 } else { above[i - step] };
            let by = match kind {
                1 => left,
                2 => above[i],
                3 => ((u16::from(left) + u16::from(above[i])) / 2) as u8,
                4 => {
                    let [a, b, c] = [left, above[i], corner].map(i16::from);
                    let p = a + b - c;
                    let far = [a, b, c].map(|v| (p - v).abs());
                    if far[0] <= far[1] && far[0] <= far[2] {
                        left
                    } else if far[1] <= far[2] {
                        above[i]
                    } else {
                        corner
                    }
                }
                _ => 0,
            };
            own[i] = own[i].wrapping_add(by);
        }
        out.extend_from_slice(&own[..line.len()]);
        above = own;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_bytes_come_back() {
        let bytes = |name: &str, packed: &[u8]| unpack(name, packed, 1 << 20, true).unwrap();
        assert_eq!(
            bytes("ASCII85Decode", b"87cURD]i,\"Ebo80~>"),
            b"Hello World!"
        );
        assert_eq!(bytes("AHx", b"48 65 6C>"), b"Hel");
        assert_eq!(bytes("RL", &[2, 1, 2, 3, 254, 9, 128]), [1, 2, 3, 9, 9, 9]);
        // The example of the specification.
        let lzw = [0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01];
        assert_eq!(
            bytes("LZWDecode", &lzw),
            [45, 45, 45, 45, 45, 65, 45, 45, 45, 66]
        );
        let long: Vec<u8> = (0..20_000u32)
            .flat_map(|i| (i % 251).to_le_bytes())
            .collect();
        let packed = rune_deflate::compress_zlib(&long, 6);
        assert_eq!(bytes("FlateDecode", &packed), long);
        // Cut off, there is still what came before.
        let half = bytes("FlateDecode", &packed[..packed.len() / 2]);
        assert!(!half.is_empty() && long.starts_with(&half));
        let bare = bytes("FlateDecode", &packed[2..]);
        assert_eq!((bare.len(), bare == long), (long.len(), true));
        assert!(unpack("FlateDecode", &packed, 100, true).unwrap().len() <= 100);
    }

    #[test]
    fn rows_are_put_back_together() {
        // One row of each kind, three bytes wide.
        let rows = [
            [0, 1, 2, 3],
            [1, 1, 1, 1],
            [2, 1, 1, 1],
            [3, 1, 1, 1],
            [4, 1, 1, 1],
        ];
        let out = unpredicted(rows.concat(), 15, 1, 8, 3);
        assert_eq!(out[..9], [1, 2, 3, 1, 2, 3, 2, 3, 4]);
        assert_eq!(out[9..12], [2, 3, 4]);
        assert_eq!(out[12..], [3, 4, 5]);
        assert_eq!(unpredicted(vec![1, 1, 1], 2, 1, 8, 3), [1, 2, 3]);
        assert_eq!(unpredicted(vec![0b0001_0001], 2, 1, 4, 2), [0b0001_0010]);
    }
}
