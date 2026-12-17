// The user's own English writings, ahead of the built-in tables in every way of typing English.
fn custom_writing_engines() -> Vec<(&'static str, Engine)> {
    let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -0.1\n").unwrap());
    let mut upstream = Engine::with_lexicon(lex.clone(), Layout::Standard);
    upstream.set_windows_input_options(0);
    upstream
        .set_upstream_english(true, false, true, true)
        .unwrap();
    let mut mixed = Engine::with_lexicon(lex, Layout::Standard);
    mixed.set_windows_input_options(0);
    mixed.set_mixed_input(true);
    mixed.set_mixed_english_writing(true);
    vec![("upstream", upstream), ("mixed", mixed)]
}
fn commit_word(engine: &mut Engine, word: &str) -> String {
    for ch in word.chars() {
        let key = match ch {
            ' ' => Key::new(KeyKind::Space),
            c if c.is_ascii_uppercase() => Key::ch(c.to_ascii_lowercase(), MOD_SHIFT),
            c => Key::ch(c, 0),
        };
        engine.key(key).unwrap();
    }
    engine.key(Key::new(KeyKind::Enter)).unwrap().commit
}
#[test]
fn custom_writings_come_before_the_built_in_ones_and_can_turn_them_off() {
    let own: HashMap<String, String> = [
        ("fooworks", "FooWorks"),
        ("barbazlab", "Bar Baz Lab"),
        ("github", "Github Inc"),
        ("claudecode", "claudecode"),
        ("chatgpt", "chatgpt"),
    ]
    .map(|(key, writing)| (key.to_string(), writing.to_string()))
    .into();
    for (mode, mut engine) in custom_writing_engines() {
        assert_eq!(commit_word(&mut engine, "Fooworks"), "Fooworks", "{mode}");
        engine.set_custom_writings(own.clone());
        for (typed, want) in [
            ("Fooworks", "FooWorks"),
            ("Barbazlab", "Bar Baz Lab"),
            ("Github", "Github Inc"),
            ("Claudecode", "Claudecode"),
            ("Chatgpt", "Chatgpt"),
            ("Macos", "macOS"),
            ("FOOWORKS", "FOOWORKS"),
            ("FooworkS", "FooworkS"),
        ] {
            assert_eq!(commit_word(&mut engine, typed), want, "{mode} {typed}");
        }
        engine.set_ascii(true).unwrap();
        assert_eq!(commit_word(&mut engine, "Fooworks"), "Fooworks", "{mode}");
        engine.set_ascii(false).unwrap();
        engine.set_custom_writings(HashMap::new());
        assert_eq!(commit_word(&mut engine, "Github"), "GitHub", "{mode}");
        assert_eq!(
            commit_word(&mut engine, "Claudecode"),
            "Claude Code",
            "{mode}"
        );
    }
    // Raw-key mixing also writes all lower case words, keeps them English before Space or a Chinese syllable, and
    // follows its switch.
    let mut mixed = custom_writing_engines().remove(1).1;
    mixed.set_custom_writings(own);
    for (typed, want) in [
        ("fooworks", "FooWorks"),
        ("claudecode", "claudecode"),
        ("barbazlab ", "Bar Baz Lab "),
        ("fooworkssu3", "FooWorks你"),
    ] {
        assert_eq!(commit_word(&mut mixed, typed), want, "{typed}");
    }
    mixed.set_mixed_english_writing(false);
    assert_eq!(commit_word(&mut mixed, "fooworks"), "fooworks");
}
