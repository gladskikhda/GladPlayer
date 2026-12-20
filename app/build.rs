//! Сборка приложения: на macOS линкуется MediaPlayer для медиауправления
//! (M5-2, ADR-0027).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-lib=framework=MediaPlayer");
    }
}
