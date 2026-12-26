//! State machine for the add-word popup: reading input, dictionary inspection, and saving.
use super::{
    paint::{Hit, Painter, View, BOTTOM_ROOM, SIDE_ROOM, TOP_ROOM},
    Answer, Content, Control,
};
use shanjie_core::engine::Layout;
use std::{
    path::PathBuf,
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

pub(super) struct Panel {
    pub(super) window: HWND,
    control: Rc<Control>,
    pub(super) owner: HWND,
    pub(super) standalone: bool,
    pub(super) scale: f32,
    theme: u32,
    appearance: crate::appearance::Appearance,
    pub(super) painter: Painter,
    word: String,
    data: PathBuf,
    reading: String,
    reading_placeholder: String,
    detail: String,
    add_label: String,
    replace: bool,
    saving: bool,
    headless: bool,
    revision: u64,
    checked_revision: Option<u64>,
    fixture_inspection: Option<crate::word_store::Inspection>,
    check_due: Option<Instant>,
    checking: bool,
    save_after_check: bool,
    pub(super) hover: Option<Hit>,
    pub(super) pressed: Option<Hit>,
    receiver: mpsc::Receiver<Answer>,
    sender: mpsc::Sender<Answer>,
}

impl Panel {
    pub(super) fn new(
        control: Rc<Control>,
        owner: HWND,
        standalone: bool,
        content: Content,
        painter: Painter,
        headless: bool,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            window: HWND::default(),
            control,
            owner,
            standalone,
            scale: 1.0,
            theme: content.theme,
            appearance: content.appearance,
            painter,
            word: content.word,
            data: content.data,
            reading: String::new(),
            reading_placeholder: "正在取得讀音建議…".into(),
            detail: "正在比對詞庫…".into(),
            add_label: "加入".into(),
            replace: true,
            saving: false,
            headless,
            revision: 0,
            checked_revision: None,
            fixture_inspection: None,
            check_due: None,
            checking: false,
            save_after_check: false,
            hover: None,
            pressed: None,
            receiver,
            sender,
        }
    }

    fn active(&self) -> bool {
        self.control.active()
    }
    fn close(&self) {
        self.control.close();
    }

    pub(super) unsafe fn redraw(&mut self) -> Result<(i32, i32)> {
        self.scale = GetDpiForWindow(self.window).max(96) as f32 / 96.0;
        let view = View {
            word: &self.word,
            reading: &self.reading,
            reading_placeholder: &self.reading_placeholder,
            detail: &self.detail,
            add_label: &self.add_label,
            saving: self.saving,
            hover: self.hover,
            pressed: self.pressed,
        };
        self.painter.draw(self.window, self.scale, &view)
    }

    pub(super) unsafe fn relayout(&mut self) -> Result<()> {
        let anchor = self.control.anchor.get();
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(
            MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST),
            &mut info,
        )
        .ok()?;
        if self.standalone && !self.headless {
            SetWindowPos(
                self.window,
                None,
                anchor.left,
                anchor.bottom,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
        }
        let (w, h) = self.redraw()?;
        let side = (SIDE_ROOM * self.scale).round() as i32;
        let top = (TOP_ROOM * self.scale).round() as i32;
        let work = info.rcWork;
        let x = if self.headless {
            -12000
        } else {
            (anchor.left - side).clamp(work.left - side, (work.right - w + side).max(work.left))
        };
        let y = if self.headless {
            -12000
        } else if anchor.bottom + h - top <= work.bottom {
            anchor.bottom - top
        } else {
            (anchor.top - h + (BOTTOM_ROOM * self.scale).round() as i32).max(work.top - top)
        };
        SetWindowPos(
            self.window,
            Some(if self.standalone {
                HWND_TOPMOST
            } else {
                HWND_TOP
            }),
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_NOSIZE,
        )
    }

    pub(super) fn hit_at(&self, lparam: LPARAM) -> Option<Hit> {
        let px = (lparam.0 & 0xffff) as i16 as f32;
        let py = ((lparam.0 >> 16) & 0xffff) as i16 as f32;
        self.painter.layout.hit(
            (px - (SIDE_ROOM * self.scale).round()) / self.scale,
            (py - (TOP_ROOM * self.scale).round()) / self.scale,
        )
    }

    // Private-desktop harness only. Return scalar values, never dereference message pointers.
    pub(super) fn fixture_value(&self, field: usize, index: usize) -> isize {
        if !self.headless || std::env::var("SHANJIE_TEST_PROFILE").as_deref() != Ok("1") {
            return 0;
        }
        let unit = |text: &str| text.encode_utf16().nth(index).unwrap_or_default() as isize;
        let info = self.fixture_inspection.as_ref();
        match field {
            1 => unit(&self.reading),
            2 => unit(&self.detail),
            3 => unit(&self.add_label),
            4 => info.map_or(0, |i| unit(&i.model_id)),
            5 => info.map_or(0, |i| {
                1 + i.builtin_word as isize + i.builtin_exact as isize
            }),
            6 => info
                .and_then(|i| i.model_word)
                .map_or(0, |found| 1 + found as isize),
            7 | 8 => {
                let layout = self.painter.layout;
                let (l, t, r, b) = if field == 7 {
                    layout.cancel
                } else {
                    layout.add
                };
                let x = (SIDE_ROOM * self.scale).round() + (l + r) * self.scale / 2.0;
                let y = (TOP_ROOM * self.scale).round() + (t + b) * self.scale / 2.0;
                (x as isize) | ((y as isize) << 16)
            }
            _ => 0,
        }
    }

    fn reading_changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.checked_revision = None;
        self.fixture_inspection = None;
        self.checking = false;
        self.check_due = Some(Instant::now() + Duration::from_millis(200));
        self.save_after_check = false;
        self.reading_placeholder = "輸入注音，空白分節".into();
        self.detail = "讀音已變更，正在重新比對…".into();
        self.add_label = "加入".into();
        // SAFETY: Redraws our own layered window.
        unsafe {
            let _ = self.relayout();
        }
    }

    pub(super) fn inspect(&mut self, suggest: bool) {
        self.checking = true;
        self.check_due = None;
        let (sender, data, word, revision) = (
            self.sender.clone(),
            self.data.clone(),
            self.word.clone(),
            self.revision,
        );
        let reading = if suggest {
            None
        } else {
            Some(self.reading.trim_end_matches('-').to_owned())
        };
        let count = crate::tsf::Count::new();
        std::thread::spawn(move || {
            let _count = count;
            let _ = sender.send(Answer::Inspected(
                revision,
                crate::broker::word_inspection(&data, &word, reading.as_deref()),
            ));
        });
    }

    pub(super) fn save(&mut self) {
        if self.saving {
            return;
        }
        let reading = self.reading.trim_end_matches('-').to_owned();
        if let Err(e) = crate::profile::dictionary_content(&format!("{reading} {}", self.word)) {
            self.detail = e.to_string();
            // SAFETY: Redraws our own layered window.
            unsafe {
                let _ = self.relayout();
            }
            return;
        }
        if self.checked_revision != Some(self.revision) {
            self.save_after_check = true;
            self.detail = "正在完成比對…".into();
            if !self.checking {
                self.inspect(false);
            }
            // SAFETY: Redraws our own layered window.
            unsafe {
                let _ = self.relayout();
            }
            return;
        }
        self.begin_save(reading);
    }

    fn begin_save(&mut self, reading: String) {
        self.saving = true;
        self.detail = "正在儲存…".into();
        // SAFETY: Redraws our own layered window.
        unsafe {
            let _ = self.relayout();
        }
        let (sender, data, word) = (self.sender.clone(), self.data.clone(), self.word.clone());
        let count = crate::tsf::Count::new();
        std::thread::spawn(move || {
            let _count = count;
            let _ = sender.send(Answer::Saved(crate::broker::word_request(
                &data,
                &word,
                Some(&reading),
            )));
        });
    }

    pub(super) fn accepts(vk: usize, ctrl: bool, alt: bool, win: bool) -> bool {
        !alt && !win
            && (!ctrl || vk == 0x41)
            && ![0x10, 0x11, 0x12, 0xa0, 0xa1, 0xa2, 0xa3].contains(&vk)
    }

    pub(super) fn key(&mut self, vk: usize, ch: Option<char>, ctrl: bool) {
        if vk == 27 {
            self.close();
            return;
        }
        if self.saving {
            return;
        }
        if vk == 13 {
            self.save();
            return;
        }
        if ctrl && vk == 0x41 {
            self.reading.clear();
            self.replace = false;
            self.reading_changed();
            return;
        }
        if vk == 8 {
            if self.replace {
                self.reading.clear();
                self.replace = false;
            } else {
                self.reading.pop();
            }
            self.reading_changed();
            return;
        }
        if vk == 32 {
            if self.replace {
                self.reading.clear();
                self.replace = false;
            }
            if !self.reading.is_empty() && !self.reading.ends_with('-') {
                self.reading.push('-');
            }
        } else if let Some(ch) = ch {
            self.push_zhuyin(ch);
        }
        self.reading.truncate(
            self.reading
                .char_indices()
                .nth(255)
                .map_or(self.reading.len(), |(i, _)| i),
        );
        self.reading_changed();
    }

    fn push_zhuyin(&mut self, ch: char) {
        if self.replace {
            self.reading.clear();
            self.replace = false;
        }
        if let Some(mark) = ['ˊ', 'ˇ', 'ˋ', '˙']
            .into_iter()
            .find(|&m| Layout::Standard.key_of_tone(m) == Some(ch))
        {
            if !self.reading.is_empty() && !self.reading.ends_with('-') {
                self.reading.push(mark);
            }
        } else if let Some((column, symbol)) = Layout::Standard.symbol_of(ch) {
            if self.reading.ends_with(['ˊ', 'ˇ', 'ˋ', '˙']) {
                self.reading.push('-');
            }
            let at = self.reading.rfind('-').map_or(0, |i| i + 1);
            let mut columns = [None; 3];
            for c in self.reading[at..].chars() {
                if let Some((i, _)) = Layout::Standard
                    .key_of_symbol(c)
                    .and_then(|k| Layout::Standard.symbol_of(k))
                {
                    columns[i] = Some(c);
                }
            }
            columns[column] = Some(symbol);
            self.reading.truncate(at);
            self.reading.extend(columns.into_iter().flatten());
        }
    }

    pub(super) unsafe fn poll(&mut self) {
        let foreground = GetForegroundWindow();
        if !self.headless
            && (!IsWindow(Some(self.owner)).as_bool() || IsIconic(self.owner).as_bool())
        {
            self.close();
            return;
        }
        if !self.headless
            && !foreground.is_invalid()
            && GetAncestor(foreground, GA_ROOT) != GetAncestor(self.owner, GA_ROOT)
            && !(self.standalone && GetAncestor(foreground, GA_ROOT) == self.window)
        {
            self.close();
            return;
        }
        if self.standalone {
            self.reassert_topmost();
        }
        if self.check_due.is_some_and(|due| Instant::now() >= due) {
            self.inspect(false);
        }
        while let Ok(answer) = self.receiver.try_recv() {
            if self.active() {
                self.apply_answer(answer);
            }
        }
    }

    unsafe fn reassert_topmost(&self) {
        let source = GetAncestor(self.owner, GA_ROOT);
        let mut cursor = GetTopWindow(None).unwrap_or_default();
        for _ in 0..512 {
            if cursor.is_invalid() || cursor == self.window {
                break;
            }
            if cursor == source {
                let _ = SetWindowPos(
                    self.window,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                break;
            }
            cursor = GetWindow(cursor, GW_HWNDNEXT).unwrap_or_default();
        }
    }

    unsafe fn apply_answer(&mut self, answer: Answer) {
        match answer {
            Answer::Saved(Ok(_)) => self.close(),
            Answer::Saved(Err(e)) => {
                self.saving = false;
                self.detail = e;
                let _ = self.relayout();
            }
            Answer::Inspected(revision, result) if revision == self.revision => {
                self.checking = false;
                self.reading_placeholder = "輸入注音，空白分節".into();
                match result {
                    Ok(info) => {
                        if self.replace {
                            self.reading = info.reading.clone();
                        }
                        self.checked_revision = Some(revision);
                        let exists = info.builtin_word
                            || info.personal_word
                            || info.model_word == Some(true);
                        self.add_label = if exists {
                            "仍要加入".into()
                        } else {
                            "加入".into()
                        };
                        self.detail = if self.reading.is_empty() {
                            "找不到讀音，請直接輸入注音；空白分節。".into()
                        } else if exists {
                            let place = match (info.personal_word, info.builtin_word) {
                                (true, _) => "個人詞庫已有此詞",
                                (false, true) => "內建詞庫已有此詞",
                                _ => "目前模型已有此詞",
                            };
                            format!("{place} · 仍可加入以自訂讀音或優先順序")
                        } else {
                            "空白分節 · Enter 加入 · Esc 取消".into()
                        };
                        if self.headless {
                            self.fixture_inspection = Some(info);
                        }
                        let auto = std::mem::take(&mut self.save_after_check);
                        let _ = self.relayout();
                        if auto && !exists {
                            self.begin_save(self.reading.trim_end_matches('-').into());
                        }
                    }
                    Err(e) => {
                        self.save_after_check = false;
                        self.detail = e;
                        let _ = self.relayout();
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn set_theme(&mut self, theme: u32) -> Result<()> {
        self.theme = theme;
        self.appearance = self.control.appearance.get();
        // SAFETY: Redraws our own layered window with updated palette.
        unsafe { self.refresh_colors() }
    }

    pub(super) unsafe fn refresh_colors(&mut self) -> Result<()> {
        self.painter.palette = crate::candidate::Palette::with(self.theme, self.appearance)?;
        let _ = self.redraw()?;
        Ok(())
    }
}
