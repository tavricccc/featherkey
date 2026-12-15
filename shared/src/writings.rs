//! English writings the user adds beside the personal dictionary (`Claude Code`), one per line. The word that gets a
//! writing is its letters in lower case without spaces, so only the writing itself is stored.
use crate::profile::{Document, Result};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path},
};

/// Typed letters -> writing.
pub type Writings = BTreeMap<String, String>;

/// The letters a writing may have: one English run of the core holds at most 32.
const LETTERS: std::ops::RangeInclusive<usize> = 2..=32;

/// Divides the personal dictionary page into its dictionary rows and its English writings. A line that starts with a
/// Latin letter is English; a dictionary row starts with Zhuyin.
pub fn split(text: &str) -> (String, String) {
    let (english, rows): (Vec<_>, Vec<_>) = text.split(['\r', '\n']).partition(|line| {
        line.trim_start()
            .starts_with(|c: char| c.is_ascii_alphabetic())
    });
    (rows.join("\n"), english.join("\n"))
}

pub fn parse(text: &str) -> Result<Writings> {
    let mut out = Writings::new();
    for line in text.split(['\r', '\n']).filter(|l| !l.trim().is_empty()) {
        let words: Vec<_> = line.split_whitespace().collect();
        let typed = words.concat().to_ascii_lowercase();
        if !typed.bytes().all(|b| b.is_ascii_alphabetic()) || !LETTERS.contains(&typed.len()) {
            return Err("英文寫法只能用英文字母與空格，共 2–32 個字母，例如 Claude Code。".into());
        }
        let writing = words.join(" ");
        if let Some(other) = out.insert(typed, writing.clone()) {
            if other != writing {
                return Err(
                    format!("「{other}」與「{writing}」的打法相同，只能保留一種寫法。").into(),
                );
            }
        }
    }
    Ok(out)
}

pub fn content(writings: &Writings) -> String {
    writings.values().map(|w| format!("{w}\n")).collect()
}

/// Whether `[input] english_writings` may be opened: nothing, or a text file of the profile folder itself.
pub fn valid_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    name.is_empty()
        || (name.ends_with(".txt")
            && matches!(parts.next(), Some(Component::Normal(_)))
            && parts.next().is_none())
}

/// The stored writings of a profile; none when it names no file or the file is gone.
pub fn current(folder: &Path, doc: &Document) -> Result<String> {
    let name = doc.get("input", "english_writings", "");
    if !valid_name(name) {
        return Err("英文寫法路徑必須是資料夾內的檔名。".into());
    }
    let path = folder.join(name);
    if name.is_empty() || !path.try_exists()? {
        return Ok(String::new());
    }
    Ok(fs::read_to_string(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_text_divides_into_rows_and_writings() {
        let (rows, english) = split("ㄋㄧˇ 你\rClaude Code\r\n  fooWorks\nㄏㄠˇ 好 -1");
        assert_eq!(
            crate::words::content(&crate::words::entries(&rows).unwrap()),
            "ㄋㄧˇ\t你\t-0.01\nㄏㄠˇ\t好\t-1\n"
        );
        assert_eq!(
            content(&parse(&english).unwrap()),
            "Claude Code\nfooWorks\n"
        );
    }

    #[test]
    fn writings_take_letters_and_spaces_and_one_form_per_word() {
        let writings = parse("  Claude   Code \nnpm\nnpm").unwrap();
        assert_eq!(writings["claudecode"], "Claude Code");
        assert_eq!(writings["npm"], "npm");
        for bad in ["GPT4", "Wi-Fi", "A", "Foo 你", &"a".repeat(33)] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse(&"a".repeat(32)).is_ok());
        assert!(parse("Claude Code\nClaudeCode").is_err());
    }

    #[test]
    fn only_a_text_file_of_the_folder_is_opened() {
        for good in ["", "english-writings-1.txt"] {
            assert!(valid_name(good), "{good}");
        }
        for bad in ["../a.txt", "a/b.txt", "C:a.txt", "..", "profile.ini"] {
            assert!(!valid_name(bad), "{bad}");
        }
    }
}
