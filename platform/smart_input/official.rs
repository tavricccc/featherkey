// Names of several words, which upstream's table of official writings ([A-Za-z]{3,32} per line) cannot hold.
fn multiword_names() -> &'static HashMap<String, &'static str> {
    static TABLE: std::sync::OnceLock<HashMap<String, &'static str>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        include_str!("multiword-names.txt")
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| (line.replace(' ', "").to_ascii_lowercase(), line))
            .collect()
    })
}

impl Engine {
    /// The writings the user added, keyed by their letters in lower case without spaces.
    pub fn set_custom_writings(&mut self, writings: HashMap<String, String>) {
        self.custom_writings = writings;
    }

    /// The writing of a word given in lower case: the user's own, then the built-in ones.
    fn official_writing(&self, lower: &str) -> Option<&str> {
        self.custom_writings
            .get(lower)
            .map(String::as_str)
            .or_else(|| official_writing(lower))
    }

    /// `english_writing` with the user's own writings first. One that is only lower case letters keeps the word as
    /// typed, which turns a built-in writing off.
    fn english_writing(&self, typed: &str) -> String {
        let lower = typed.to_ascii_lowercase();
        let plain = typed.is_ascii() && typed.get(1..) == lower.get(1..);
        match self.custom_writings.get(&lower).filter(|_| plain) {
            Some(own) if *own == lower => typed.to_string(),
            Some(own) => own.clone(),
            None if is_url_scheme(&lower) => typed.to_string(),
            None => english_writing(typed),
        }
    }
}

/// The built-in writing of a word given in lower case: upstream's table, then the names of several words.
fn official_writing(lower: &str) -> Option<&'static str> {
    english_table()
        .get(lower)
        .or_else(|| multiword_names().get(lower))
        .copied()
}
