// Double Pinyin under upstream English (BopoMola v1.2.2), through the Windows key boundary.
fn shuangpin_engine(english: bool) -> Engine {
    let lex = Lexicon::parse("ㄓˊ 值 -0.1\nㄓˊ 直 -0.3\nㄋㄧˇ 你 -0.1\n").unwrap();
    let mut e = Engine::with_lexicon(Arc::new(lex), Layout::Flypy);
    e.set_windows_input_options(0);
    e.set_mixed_input(false);
    assert!(e.set_mixed_words("cp\tㄓˊ\tCP值\t100\n"));
    e.set_upstream_english(english, false, true, true).unwrap();
    e
}
fn shuangpin_keys(e: &mut Engine, keys: &str) -> Output {
    let mut out = e.view(true, String::new());
    for ch in keys.chars() {
        let key = match ch {
            ' ' => Key::new(KeyKind::Space),
            c if c.is_ascii_uppercase() => Key::ch(c.to_ascii_lowercase(), MOD_SHIFT),
            c => Key::ch(c, 0),
        };
        out = e.key(key).unwrap();
    }
    out
}
#[test]
fn shuangpin_shift_letters_open_an_english_run_that_takes_a_mixed_word() {
    let mut e = shuangpin_engine(true);
    assert!(e.english, "upstream English turns on for Double Pinyin");
    let run = shuangpin_keys(&mut e, "CP");
    assert_eq!(run.preedit, "CP");
    assert_eq!(
        (run.english_run_utf16_start, run.english_run_utf16_len),
        (0, 2)
    );
    assert_eq!(shuangpin_keys(&mut e, " vi").preedit, "CP值");
    assert_eq!(e.key(Key::new(KeyKind::Space)).unwrap().commit, "CP值");
    // A run committed on its own keeps the typed letters.
    shuangpin_keys(&mut e, "Ok");
    assert_eq!(e.key(Key::new(KeyKind::Enter)).unwrap().commit, "Ok");
}
#[test]
fn shuangpin_lowercase_keys_match_a_mixed_word() {
    let mut e = shuangpin_engine(true);
    let out = shuangpin_keys(&mut e, "cpvi");
    assert!(
        out.preedit == "CP值" || out.candidates.iter().any(|c| c == "CP值"),
        "preedit={} candidates={:?}",
        out.preedit,
        out.candidates
    );
}
#[test]
fn shuangpin_without_upstream_english_keeps_plain_double_pinyin() {
    let mut e = shuangpin_engine(false);
    assert!(!e.english);
    let out = shuangpin_keys(&mut e, "C");
    assert_eq!(
        out.english_run_utf16_len, 0,
        "no English run: {}",
        out.preedit
    );
    e.reset(ResetMode::Discard);
    assert_eq!(shuangpin_keys(&mut e, "ni").preedit, "你");
}
