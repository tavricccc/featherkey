use super::*;

unsafe fn pump() {
    let mut message = MSG::default();
    while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
        let _ = TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}

unsafe fn click(window: HWND, (left, top, right, bottom): layout::Rect) {
    let scale = GetDpiForWindow(window).max(96) as f32 / 96.0;
    let (x, y) = (
        paint::px((left + right) / 2, scale),
        paint::px((top + bottom) / 2, scale),
    );
    let at = LPARAM(((y as isize) << 16) | (x as isize & 0xffff));
    SendMessageW(window, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(at));
    SendMessageW(window, WM_LBUTTONUP, Some(WPARAM(0)), Some(at));
}

#[test]
fn clicked_symbols_are_typed_remembered_and_saved_on_close() {
    // SAFETY: The panel and every message it receives stay on this spawned thread.
    std::thread::spawn(|| unsafe {
        let folder =
            std::env::temp_dir().join(format!("featherkey-symbols-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("recent-symbols.txt");
        std::fs::write(&file, "①").unwrap();
        let picked = Rc::new(RefCell::new(String::new()));
        let sink = picked.clone();
        let palette = crate::candidate::Palette::with(0, Default::default()).unwrap();
        let panel = SymbolPanel::open(
            None,
            POINT {
                x: -12000,
                y: -12000,
            },
            &palette,
            Some(file.clone()),
            Box::new(move |symbol| sink.borrow_mut().push(symbol)),
        )
        .unwrap();
        let window = panel.window;

        // The saved list opens on the recent page; it keeps its order while clicked.
        click(window, layout::symbol(0));
        assert_eq!(*picked.borrow(), "①");
        let arrows = CATEGORIES.iter().position(|c| c.name == "箭頭").unwrap() + 1;
        click(window, layout::page(arrows));
        click(window, layout::symbol(2));
        click(window, layout::symbol(2));
        assert_eq!(*picked.borrow(), "①→→");
        click(
            window,
            layout::symbol(CATEGORIES[arrows - 1].symbols.chars().count()),
        );
        assert_eq!(
            picked.borrow().chars().count(),
            3,
            "an empty cell types nothing"
        );

        click(window, layout::close());
        pump();
        assert!(!panel.alive());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "→①");
        drop(panel);
        std::fs::remove_dir_all(&folder).unwrap();
    })
    .join()
    .unwrap();
}
