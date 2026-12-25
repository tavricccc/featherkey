use super::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;

const NEAR: RECT = RECT {
    left: -12000,
    top: -12000,
    right: -12000,
    bottom: -11980,
};

unsafe fn pump() {
    let mut message = MSG::default();
    while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
        let _ = TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}

unsafe fn click(window: HWND, (left, top, right, bottom): layout::Area) {
    let scale = GetDpiForWindow(window).max(96) as f32 / 96.0;
    let x = (((left + right) / 2.0 + paint::SIDE_ROOM) * scale) as isize;
    let y = (((top + bottom) / 2.0 + paint::TOP_ROOM) * scale) as isize;
    let at = LPARAM((y << 16) | (x & 0xffff));
    SendMessageW(window, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(at));
    SendMessageW(window, WM_LBUTTONUP, Some(WPARAM(0)), Some(at));
}

unsafe fn open(
    side: Side,
    file: PathBuf,
    remember: bool,
    picked: &Rc<RefCell<String>>,
) -> SymbolPanel {
    let sink = picked.clone();
    SymbolPanel::open(Options {
        owner: None,
        near: NEAR,
        side,
        palette: crate::candidate::Palette::with(0, Default::default()).unwrap(),
        animation: Animation::Off,
        recent_file: Some(file),
        remember,
        kept: Kept::default(),
        pick: Box::new(move |text| sink.borrow_mut().push_str(text)),
    })
    .unwrap()
}

/// Runs `test` on a thread of its own with a folder that is removed afterwards.
fn with_folder(name: &str, test: impl FnOnce(PathBuf) + Send + 'static) {
    let folder = std::env::temp_dir().join(format!("featherkey-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("recent-symbols.txt");
    std::thread::spawn(move || test(file)).join().unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
}

fn type_keys(panel: &SymbolPanel, keys: &str) {
    keys.chars().for_each(|c| panel.key(Key::Type(c)));
}

#[test]
fn clicked_symbols_are_typed_remembered_and_saved_on_close() {
    // SAFETY: The panel and every message it receives stay on the test's thread.
    with_folder("symbols", |file| unsafe {
        std::fs::write(&file, "①").unwrap();
        let picked = Rc::new(RefCell::new(String::new()));
        let panel = open(Side::Symbols, file.clone(), true, &picked);
        let window = panel.window;
        // The saved list opens on the recent page; it keeps its order while clicked.
        click(window, layout::cell(0));
        assert_eq!(*picked.borrow(), "①");
        assert!(
            !panel.takes(Key::Type('a')) && panel.takes(Key::Escape),
            "after a click the keyboard types in the app again"
        );
        let pages = Side::Symbols.page_names();
        let arrows = pages.iter().position(|&n| n == "箭頭").unwrap() + 1;
        click(window, layout::tab(arrows, pages.len() + 1));
        click(window, layout::cell(2));
        click(window, layout::cell(2));
        assert_eq!(*picked.borrow(), "①→→");
        panel.key(Key::Escape);
        pump();
        assert!(!panel.alive());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "→\n①\n");
    });
}

#[test]
fn searches_type_one_entry_after_another_until_the_panel_is_closed() {
    // SAFETY: The panel and every message it receives stay on the test's thread.
    with_folder("emoji", |file| unsafe {
        let picked = Rc::new(RefCell::new(String::new()));
        let panel = open(Side::Emoji, file.clone(), true, &picked);
        type_keys(&panel, "5ps93");
        panel.key(Key::Escape);
        assert!(panel.alive(), "Esc clears a search before it closes");
        type_keys(&panel, "5ps93");
        panel.key(Key::Pick { close: false });
        panel.key(Key::Pick { close: false });
        type_keys(&panel, "pizza");
        panel.key(Key::Pick { close: false });
        pump();
        assert!(panel.alive());
        assert_eq!(*picked.borrow(), "🧋🧋🍕");
        panel.key(Key::Escape);
        pump();
        assert!(!panel.alive(), "after typing an entry, Esc closes at once");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "🍕\n🧋\n");
    });
}

#[test]
fn a_private_field_leaves_no_recent_list() {
    // SAFETY: The panel and every message it receives stay on the test's thread.
    with_folder("private", |file| unsafe {
        let picked = Rc::new(RefCell::new(String::new()));
        let panel = open(Side::Emoji, file.clone(), false, &picked);
        type_keys(&panel, "pizza");
        panel.key(Key::Pick { close: true });
        pump();
        assert_eq!(*picked.borrow(), "🍕");
        assert!(!panel.alive() && !file.exists());
    });
}

#[test]
fn arrows_scroll_the_page_and_an_empty_result_types_nothing() {
    let mut model = Model::new(Side::Emoji, Vec::new(), Box::new(|_| true));
    assert_eq!(model.page, 1, "nothing was used yet");
    for _ in 0..ROWS {
        model.key(Key::Down);
    }
    assert_eq!((model.selected, model.top), (ROWS * COLUMNS, 1));
    model.key(Key::Screen { down: true });
    assert!(model.selected >= model.top * COLUMNS);
    assert!(model.selected < (model.top + ROWS) * COLUMNS);
    for _ in 0..1000 {
        model.key(Key::Right);
    }
    assert_eq!(model.selected, model.shown.len() - 1);
    for c in "zzzzzz".chars() {
        model.key(Key::Type(c));
    }
    assert!(model.shown.is_empty());
    assert!(matches!(
        model.key(Key::Pick { close: true }),
        Outcome::Nothing
    ));
}
