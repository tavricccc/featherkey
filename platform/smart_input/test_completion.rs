fn completing_engine() -> Engine {
    let mut e = engine();
    e.set_mixed_english_writing(true);
    e.set_prediction(true).unwrap();
    e
}
fn item(out: &Output, word: &str) -> usize {
    out.candidates
        .iter()
        .position(|c| c == word)
        .unwrap_or_else(|| panic!("{word} is not in {:?}", out.candidates))
}
#[test]
fn raw_english_completions_replace_only_the_typed_letters() {
    for (before, shown) in [("", ""), ("su3", "你")] {
        let mut e = completing_engine();
        type_keys(&mut e, before);
        let out = type_keys(&mut e, "github".split_at(4).0);
        assert_eq!(out.preedit, format!("{shown}gith"));
        assert_eq!(out.selected, None, "the row waits for Tab");
        let at = item(&out, "GitHub");
        assert_eq!(e.key(Key::new(KeyKind::Tab)).unwrap().selected, Some(0));
        for _ in 0..at {
            e.key(Key::new(KeyKind::Right)).unwrap();
        }
        let out = e.key(Key::new(KeyKind::Enter)).unwrap();
        assert_eq!(
            (out.preedit, out.commit),
            (format!("{shown}GitHub"), String::new())
        );
        assert_eq!(
            e.key(Key::new(KeyKind::Enter)).unwrap().commit,
            format!("{shown}GitHub")
        );
    }
}
#[test]
fn chosen_completion_continues_like_typed_english() {
    let choose = |e: &mut Engine| {
        let out = type_keys(e, "gith");
        let at = item(&out, "GitHub");
        e.key(Key::new(KeyKind::Tab)).unwrap();
        let digit = char::from_digit(at as u32 + 1, 10).unwrap();
        assert_eq!(e.key(Key::ch(digit, 0)).unwrap().preedit, "GitHub");
    };
    let mut e = completing_engine();
    choose(&mut e);
    assert_eq!(type_keys(&mut e, " ").preedit, "GitHub ");
    assert_eq!(type_keys(&mut e, "su3").preedit, "GitHub 你");
    e.reset(ResetMode::Discard);
    choose(&mut e);
    assert_eq!(type_keys(&mut e, "su3").preedit, "GitHub你");
    e.reset(ResetMode::Discard);
    choose(&mut e);
    assert_eq!(
        e.key(Key::new(KeyKind::Backspace)).unwrap().preedit,
        "GitHu"
    );
}
#[test]
fn completions_leave_other_keys_and_zhuyin_alone() {
    // The same keys with and without prediction, never entering the row.
    for keys in [
        "gith ",
        "gith,",
        "su3gith su3",
        "gith3",
        "callsu3",
        "su3cl3",
        "ji3",
        "gith\n",
    ] {
        let run = |predict: bool| {
            let mut e = completing_engine();
            e.set_prediction(predict).unwrap();
            let mut committed = String::new();
            let mut out = type_keys(&mut e, "");
            for ch in keys.chars() {
                out = match ch {
                    '\n' => e.key(Key::new(KeyKind::Enter)).unwrap(),
                    _ => type_keys(&mut e, &ch.to_string()),
                };
                committed.push_str(&out.commit);
            }
            (committed, out.preedit)
        };
        assert_eq!(run(true), run(false), "{keys:?}");
    }
    let mut e = completing_engine();
    let hint = type_keys(&mut e, "gj");
    assert_eq!(
        hint.candidates,
        ["ㄕㄨ", "gj"],
        "a possible reading keeps its hint"
    );
    e.reset(ResetMode::Discard);
    e.set_prediction(false).unwrap();
    assert!(type_keys(&mut e, "gith").candidates.is_empty());
}
#[test]
fn leaving_the_completion_row_keeps_the_typed_letters() {
    let shift_tab = Key {
        kind: KeyKind::Tab,
        ch: '\0',
        modifiers: MOD_SHIFT,
    };
    for leave in [Key::new(KeyKind::Esc), shift_tab] {
        let mut e = completing_engine();
        type_keys(&mut e, "gith");
        e.key(Key::new(KeyKind::Tab)).unwrap();
        let out = e.key(leave).unwrap();
        assert_eq!((out.preedit.as_str(), out.selected), ("gith", None));
        assert!(!out.candidates.is_empty());
        e.key(Key::new(KeyKind::Tab)).unwrap();
        let out = type_keys(&mut e, "u");
        assert_eq!((out.preedit.as_str(), out.selected), ("githu", None));
        for _ in 0.."githu".len() {
            e.key(Key::new(KeyKind::Backspace)).unwrap();
        }
        let out = e.key(Key::new(KeyKind::Backspace)).unwrap();
        assert!(out.preedit.is_empty() && out.candidates.is_empty());
    }
}
#[test]
fn completions_follow_the_typed_case_and_writing_options() {
    let mut e = completing_engine();
    e.set_mixed_english_writing(false);
    item(&type_keys(&mut e, "gith"), "github");
    e.reset(ResetMode::Discard);
    e.set_mixed_english_writing(true);
    e.set_custom_writings(HashMap::from([("github".into(), "github".into())]));
    item(&type_keys(&mut e, "gith"), "github");
    e.reset(ResetMode::Discard);
    e.set_custom_writings(HashMap::new());
    for ch in "GITH".chars() {
        e.key_with_latin(Key::ch(ch.to_ascii_lowercase(), 0), Some(ch))
            .unwrap();
    }
    item(&e.view(true, String::new()), "GITHUB");
}
#[test]
fn entered_completions_mark_the_typed_letters_as_active() {
    for (before, start) in [("", 0), ("su3", 1)] {
        let mut e = completing_engine();
        type_keys(&mut e, before);
        type_keys(&mut e, "gith");
        let out = e.key(Key::new(KeyKind::Tab)).unwrap();
        assert_eq!(out.selected, Some(0));
        assert_eq!(
            (out.active_span_utf16_start, out.active_span_utf16_len),
            (start, 4),
            "the letters a completion replaces, not the word before them"
        );
    }
}
