//! The languages Mugen has, by the names of their files in `languages/`. `build.rs` reads this list
//! too.

// The number is what the preferences hold. Give a new language one that was never used: 4 and 9
// belonged to languages that Mugen no longer has. The letters are the country whose flag
// stands beside the name.
pub const LANGUAGES: [(&str, &str, u8, [u8; 2]); 13] = [
    ("en", "English", 0, *b"US"),
    ("zh-Hans", "简体中文", 1, *b"CN"),
    ("hi", "हिन्दी", 2, *b"IN"),
    ("es", "Español", 3, *b"ES"),
    ("fr", "Français", 5, *b"FR"),
    ("bn", "বাংলা", 6, *b"BD"),
    ("pt-BR", "Português (Brasil)", 7, *b"BR"),
    ("id", "Bahasa Indonesia", 8, *b"ID"),
    ("ru", "Русский", 10, *b"RU"),
    ("de", "Deutsch", 11, *b"DE"),
    ("ja", "日本語", 12, *b"JP"),
    ("ko", "한국어", 13, *b"KR"),
    ("it", "Italiano", 14, *b"IT"),
];
