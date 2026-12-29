//! Bundles the interface catalogs and gives Windows its icon, name and version.

use rune_update::win_install::resources::{Resources, embed};
use std::path::Path;
#[path = "src/interface/languages.rs"]
mod languages;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/interface/languages.rs");
    println!("cargo:rerun-if-changed=languages");
    let mut files = String::from("[");
    for (tag, ..) in languages::LANGUAGES {
        let file = format!("languages/{tag}.json");
        if tag == "en" || Path::new(&file).is_file() {
            files.push_str(&format!(
                r#"include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/{file}")),"#
            ));
        } else {
            files.push_str("&[],");
        }
    }
    let out = std::env::var_os("OUT_DIR").unwrap();
    std::fs::write(Path::new(&out).join("catalogs.rs"), files + "]").unwrap();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // Windows gives the main thread 1 MB, where other systems give 8. Boards within boards need more.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
    let resources = Resources::new(
        Path::new("assets/icon/mugen.ico"),
        Path::new("assets/mugen.manifest"),
        "mugen.exe",
        env!("CARGO_PKG_VERSION"),
    )
    .names("Mugen", "Mugen", "");
    embed(&resources).expect("embed the Windows icon and version");
}
