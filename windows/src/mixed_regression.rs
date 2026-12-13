//! Public fixtures only; no installed data or user settings.
// This module is compiled only for tests. RELEASE feeds the sealed model/data
// directory; standalone Cargo tests retain their existing dist/data default.
fn test_data_root() -> std::path::PathBuf {
    std::env::var_os("SHANJIE_TEST_DATA_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist/data"))
}

use shanjie_core::{
    engine::{Engine, Key, KeyKind, Layout, ResetMode, MOD_SHIFT},
    lm::Profile,
    Lexicon,
};
use std::sync::Arc;

fn press(e: &mut Engine, keys: &str) -> shanjie_core::engine::Output {
    let mut out = None;
    for ch in keys.chars() {
        let key = if ch == ' ' {
            Key::new(KeyKind::Space)
        } else {
            Key::ch(ch, 0)
        };
        out = Some(
            e.key_with_latin(key, ch.is_ascii_alphabetic().then_some(ch))
                .unwrap(),
        );
    }
    out.unwrap()
}

// CTest invokes the fully qualified test names with --exact. Keep one Rust test namespace.
include!("mixed_regression/symbols.rs");
include!("mixed_regression/number_row.rs");
include!("mixed_regression/lexicon.rs");
include!("mixed_regression/decimal.rs");
include!("mixed_regression/zhuyin.rs");
include!("mixed_regression/english.rs");
include!("mixed_regression/sentences.rs");
include!("mixed_regression/prediction.rs");
include!("mixed_regression/correction.rs");
include!("mixed_regression/key_policy.rs");
