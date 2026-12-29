//! Which country an address is in, and that country's flag. Both come from files that are part of
//! Mugen, so nobody is asked about anybody's address.

use rune::Pixels;
use std::cell::RefCell;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::OnceLock;

type Code = [u8; 2];

/// Where each country's addresses begin, in order, and which country it is from there on.
struct Marks {
    starts: Vec<u32>,
    codes: Vec<u8>,
}

struct Table {
    codes: Vec<Code>,
    v4: Marks,
    /// By the first 48 bits.
    v6: MarksWide,
}

struct MarksWide {
    starts: Vec<u64>,
    codes: Vec<u8>,
}

/// The table is part of the program, so it is as it was written.
fn table() -> Option<&'static Table> {
    static TABLE: OnceLock<Option<Table>> = OnceLock::new();
    TABLE.get_or_init(read).as_ref()
}

fn read() -> Option<Table> {
    let packed = include_bytes!("../../assets/tables/countries.bin");
    let (length, packed) = packed.split_first_chunk()?;
    let mut bytes = Vec::new();
    let length = u32::from_le_bytes(*length) as usize;
    rune_deflate::inflate_raw_stream(packed, 0, &mut bytes, length).ok()?;
    let (count, rest) = bytes.split_first()?;
    let (codes, rest) = rest.split_at_checked(usize::from(*count) * 2)?;
    let (codes, _) = codes.as_chunks();
    let (v4, v4_codes, rest) = marks(rest)?;
    let (v6, v6_codes, _) = marks(rest)?;
    Some(Table {
        codes: codes.to_vec(),
        v4: Marks {
            starts: v4.into_iter().map(|start| start as u32).collect(),
            codes: v4_codes,
        },
        v6: MarksWide {
            starts: v6,
            codes: v6_codes,
        },
    })
}

/// Reads starts, each as how far it is from the last one, and as many codes.
fn marks(from: &[u8]) -> Option<(Vec<u64>, Vec<u8>, &[u8])> {
    let (count, rest) = from.split_first_chunk()?;
    let (length, rest) = rest.split_first_chunk()?;
    let count = u32::from_le_bytes(*count) as usize;
    let (steps, rest) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
    let (codes, rest) = rest.split_at_checked(count)?;
    let mut starts = Vec::with_capacity(count);
    let (mut at, mut step, mut shift) = (0, 0, 0);
    for byte in steps {
        step |= u64::from(byte & 0x7f) << shift;
        shift += 7;
        if byte & 0x80 == 0 {
            at += step;
            starts.push(at);
            (step, shift) = (0, 0);
        }
    }
    (starts.len() == count).then(|| (starts, codes.to_vec(), rest))
}

/// Whether an address is one on the internet, not one in somebody's home.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            // The second is what providers use between them and their customers.
            !(ip.is_private()
                || a == 100 && (64..128).contains(&b)
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.is_multicast()
                || ip.is_broadcast()
                || ip.is_documentation())
        }
        IpAddr::V6(ip) => ip.segments()[0] & 0xe000 == 0x2000,
    }
}

/// The two letters of the country an address is in.
pub fn of(ip: IpAddr) -> Option<Code> {
    let ip = ip.to_canonical();
    if !is_public(ip) {
        return None;
    }
    let table = table()?;
    let code = match ip {
        IpAddr::V4(ip) => {
            let at = table.v4.starts.partition_point(|s| *s <= ip.to_bits());
            *table.v4.codes.get(at.checked_sub(1)?)?
        }
        IpAddr::V6(ip) => {
            let ip = (ip.to_bits() >> 80) as u64;
            let at = table.v6.starts.partition_point(|s| *s <= ip);
            *table.v6.codes.get(at.checked_sub(1)?)?
        }
    };
    table.codes.get(usize::from(code).checked_sub(1)?).copied()
}

/// A country's flag, and how wide it is for its height.
pub fn flag(code: Code) -> Option<(Pixels, f32)> {
    thread_local! {
        static SEEN: RefCell<HashMap<Code, Option<(Pixels, f32)>>> = RefCell::default();
    }
    SEEN.with_borrow_mut(|seen| {
        let flag = seen.entry(code).or_insert_with(|| {
            let (w, h, rgba) = rune::image::png_rgba_bytes(packed(code)?)?;
            let pixels = Pixels::new();
            pixels.set(w, h, rgba);
            Some((pixels, w as f32 / h.max(1) as f32))
        });
        flag.clone()
    })
}

fn packed(code: Code) -> Option<&'static [u8]> {
    const HEAD: usize = 6;
    let bytes: &'static [u8] = include_bytes!("../../assets/tables/flags.bin");
    let (count, rest) = bytes.split_first_chunk()?;
    let count = usize::from(u16::from_le_bytes(*count));
    let (heads, all) = rest.split_at_checked(count * HEAD)?;
    let mut at = 0;
    for head in heads.as_chunks::<HEAD>().0 {
        let [a, b, length @ ..] = *head;
        let length = u32::from_le_bytes(length) as usize;
        if [a, b] == code {
            return all.get(at..at + length);
        }
        at += length;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_have_countries_and_countries_flags() {
        let code = |ip: &str| of(ip.parse().unwrap());
        // Networks of universities, which have been where they are for decades.
        assert_eq!(code("18.7.22.69"), Some(*b"US"));
        assert_eq!(code("129.132.1.1"), Some(*b"CH"));
        assert_eq!(code("::ffff:129.132.1.1"), Some(*b"CH"));
        assert_eq!(code("2001:67c:10ec::1"), Some(*b"CH"));
        for home in [
            "192.168.1.4",
            "10.0.0.1",
            "100.64.3.2",
            "127.0.0.1",
            "fe80::1",
            "::1",
        ] {
            assert_eq!(code(home), None, "{home}");
        }
        let (_, wide) = flag(*b"CH").unwrap();
        assert!((0.5..3.0).contains(&wide));
        assert!(flag(*b"??").is_none());
    }
}
