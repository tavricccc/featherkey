const URL_SCHEMES: &[&str] = &["http", "https", "ftp", "ftps", "ws", "wss", "file"];

fn is_url_scheme(word: &str) -> bool {
    URL_SCHEMES
        .iter()
        .any(|scheme| word.eq_ignore_ascii_case(scheme))
}

impl Engine {
    fn url_character(&self, key: Key) -> Option<char> {
        if !(self.mixed_input || self.english)
            || self.ascii
            || self.zhuyin_only
            || key.kind != KeyKind::Char
            || key.modifiers & !MOD_SHIFT != 0
            || self.cands.is_some()
            || self.pred_sel.is_some()
            || self.drun.is_some()
        {
            return None;
        }
        let ch = if key.ch.is_ascii_alphabetic() {
            self.latin_character(key)
        } else if key.modifiers == MOD_SHIFT {
            HALF_PUNCT_SHIFT
                .iter()
                .find(|entry| entry.keycap == key.ch)?
                .ascii
        } else {
            key.ch
        };
        if !self.run.is_empty() || !self.mixed_raw.is_empty() {
            let word = if self.run.is_empty() {
                &self.mixed_raw
            } else {
                &self.run
            };
            return (ch == ':' && is_url_scheme(word)).then_some(ch);
        }
        if self.windows_phonetic_pending() || !ch.is_ascii_graphic() {
            return None;
        }
        self.url_before_cursor(ch).then_some(ch)
    }

    // Read the editable tokens so deleting a slash or moving the cursor also changes the context.
    fn url_before_cursor(&self, next: char) -> bool {
        let mut tail = self.syls[..self.cursor]
            .iter()
            .rev()
            .map_while(|s| s.strip_prefix(PUNCT_PREFIX))
            .flat_map(|s| s.bytes().rev());
        let mut first = Some(next as u8);
        let mut second = None;
        while let Some(byte) = tail.next() {
            if !byte.is_ascii_graphic() {
                break;
            }
            if byte == b':' && first == Some(b'/') && second.is_none_or(|c| c == b'/') {
                if URL_SCHEMES.iter().any(|scheme| {
                    let mut prefix = tail.clone();
                    scheme
                        .bytes()
                        .rev()
                        .all(|c| prefix.next().is_some_and(|b| b.eq_ignore_ascii_case(&c)))
                        && !prefix.next().is_some_and(|b| b.is_ascii_alphanumeric())
                }) {
                    return true;
                }
            }
            second = first;
            first = Some(byte);
        }
        false
    }
}
