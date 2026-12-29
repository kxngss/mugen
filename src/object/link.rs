//! Where words or a whole object lead: to an address on the web, or to another page of the board.
//! Boards come from other people, so an address is looked at again each time before it opens.

use crate::file::Stored;
use rune::rune_json::{Value, json};
use std::sync::Arc;

/// The longest address there may be, in bytes.
pub const MOST: usize = 2048;

/// What linked words show in, readable on light and dark paper alike.
pub const INK: u32 = 0x2f7de1;

#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    Web(Arc<str>),
    /// By its id. A file has its place among the pages instead, as ids only last for one run.
    Page(u64),
}

impl Link {
    /// The address somebody typed, if it is one that may be opened.
    pub fn typed(words: &str) -> Option<Self> {
        let words = words.trim();
        let whole = match scheme(words) {
            Some(_) => words.to_owned(),
            None if words.contains('@') && !words.contains('/') => format!("mailto:{words}"),
            None if words.contains('.') || words.starts_with("localhost") => {
                format!("https://{words}")
            }
            None => return None,
        };
        let link = Self::Web(whole.into());
        link.address().is_some().then_some(link)
    }

    /// The address to open, unless it is of a kind that is never opened.
    pub fn address(&self) -> Option<&str> {
        let Self::Web(address) = self else {
            return None;
        };
        let odd = |c: char| c.is_whitespace() || c.is_control();
        if address.len() > MOST || address.contains(odd) {
            return None;
        }
        let kind = scheme(address)?;
        let rest = &address[kind.len() + 1..];
        let fits = match kind.to_ascii_lowercase().as_str() {
            "http" | "https" => rest.strip_prefix("//").is_some_and(|host| {
                host.starts_with(|c: char| c.is_alphanumeric() || c == '[')
            }),
            "mailto" => !rest.is_empty(),
            _ => false,
        };
        fits.then_some(address)
    }

    /// What to call it: an address without what goes without saying.
    pub fn name(&self, pages: &[crate::canvas::Page]) -> String {
        match self {
            Self::Web(address) => {
                let plain = ["https://", "http://", "mailto:"];
                let short = plain.iter().find_map(|start| address.strip_prefix(start));
                short.unwrap_or(address).trim_end_matches('/').to_owned()
            }
            Self::Page(id) => match pages.iter().find(|page| page.id as u64 == *id) {
                Some(page) => page.name.clone(),
                None => tr!("tools.link.a_page_that_is_gone").into(),
            },
        }
    }

    /// The same with another id for its page. None if that has none.
    pub fn repaged(&self, page: impl Fn(u64) -> Option<u64>) -> Option<Self> {
        match self {
            Self::Web(_) => Some(self.clone()),
            Self::Page(id) => page(*id).map(Self::Page),
        }
    }
}

/// What stands before the colon, unless that is a host with its port.
fn scheme(address: &str) -> Option<&str> {
    let (kind, rest) = address.split_once(':')?;
    let named = kind.starts_with(|c: char| c.is_ascii_alphabetic())
        && (kind.chars()).all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-'));
    let port = rest.split('/').next().unwrap_or_default();
    let port = !port.is_empty() && port.chars().all(|c| c.is_ascii_digit());
    (named && !port).then_some(kind)
}

impl Stored for Link {
    fn store(&self) -> Value {
        match self {
            Self::Web(address) => json!({ "web": &**address }),
            Self::Page(id) => json!({ "page": *id }),
        }
    }

    fn restore(from: &Value) -> Option<Self> {
        match from.get("web") {
            Some(address) => Some(Self::Web(address.as_str()?.into())),
            None => Some(Self::Page(from.get("page")?.as_u64()?)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_safe_addresses_open() {
        let typed = |words: &str| {
            Link::typed(words).and_then(|link| link.address().map(str::to_owned))
        };
        assert_eq!(typed(" example.com/a ").as_deref(), Some("https://example.com/a"));
        assert_eq!(typed("localhost:3000/x").as_deref(), Some("https://localhost:3000/x"));
        assert_eq!(typed("me@example.com").as_deref(), Some("mailto:me@example.com"));
        assert_eq!(typed("HTTP://a.b").as_deref(), Some("HTTP://a.b"));
        for bad in [
            "javascript:alert(1)",
            "file:///C:/a.exe",
            "\\\\server\\share.x",
            "https:a.b",
            "https://",
            "https://a.b/c d",
            "ms-settings:x",
            "word",
            "",
        ] {
            assert_eq!(typed(bad), None, "{bad}");
        }
        // One from a file or from somebody else is no different.
        assert!(Link::Web("file:///x".into()).address().is_none());
    }

    #[test]
    fn links_are_stored() {
        for link in [Link::Web("https://a.b".into()), Link::Page(7)] {
            assert_eq!(Link::restore(&link.store()), Some(link));
        }
    }
}
