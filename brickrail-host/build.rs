//! Tells the crate where the built web UI is, for `web_ui` to embed. A
//! build with no built UI embeds an empty folder: the daemon then serves the
//! socket alone.

use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let built_web_ui = manifest_dir.join("../web/dist");
    // Cargo runs this again on every build for as long as the folder is
    // missing.
    println!("cargo:rerun-if-changed={}", built_web_ui.display());
    let embedded_dir = if built_web_ui.join("index.html").is_file() {
        built_web_ui.canonicalize().unwrap()
    } else {
        println!(
            "cargo:warning=web/dist is not built: this build serves no web UI (`npm --prefix web run build`)"
        );
        let empty_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("no-web-ui");
        std::fs::create_dir_all(&empty_dir).unwrap();
        empty_dir
    };
    println!(
        "cargo:rustc-env=BRICKRAIL_WEB_UI_DIR={}",
        embedded_dir.display()
    );
}
