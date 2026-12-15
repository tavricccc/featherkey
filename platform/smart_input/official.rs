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

/// The official writing of a word given in lower case: upstream's table, then the names of several words.
fn official_writing(lower: &str) -> Option<&'static str> {
    english_table()
        .get(lower)
        .or_else(|| multiword_names().get(lower))
        .copied()
}
