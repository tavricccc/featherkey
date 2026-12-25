//! Panel search. The typed keys are read both as Zhuyin on the standard keyboard, with no character to choose, and as
//! English, so neither needs a mode switch. Tones and all but the first symbol of each syllable may be left out.
use super::{catalog, EntryRef, Side};
use shanjie_core::engine::Layout;

/// Results shown for one search.
const LIMIT: usize = 120;
const TONES: [char; 5] = ['ˉ', 'ˊ', 'ˇ', 'ˋ', '˙'];

#[derive(Default)]
pub struct Found {
    pub entries: Vec<EntryRef>,
    /// The typed keys as the best result reads them: Zhuyin, or the English typed.
    pub label: String,
}

/// How well a word fits, best first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Whole,
    /// The start of a word, its last syllable perhaps unfinished.
    Start,
    /// Some syllable is given by its first symbols only.
    Short,
    /// Whole syllables from the middle of a word.
    Inside,
}

fn zhuyin(keys: &str) -> Option<Vec<char>> {
    let tone = |key| {
        TONES[1..]
            .iter()
            .copied()
            .find(|&t| Layout::Standard.key_of_tone(t) == Some(key))
    };
    keys.chars()
        .map(|key| match key {
            ' ' => Some(TONES[0]),
            _ => Layout::Standard
                .symbol_of(key)
                .map(|(_, symbol)| symbol)
                .or_else(|| tone(key)),
        })
        .collect()
}

/// Splits a syllable into its symbols and its tone, the first tone being unmarked.
fn parts(syllable: &str) -> (&str, char) {
    match syllable.chars().next_back().filter(|c| TONES.contains(c)) {
        Some(tone) => (&syllable[..syllable.len() - tone.len_utf8()], tone),
        None => (syllable, TONES[0]),
    }
}

/// Fits `typed` to the start of `reading`, every way its symbols can be shared between the syllables.
fn from_start(typed: &[char], reading: &str) -> Option<Fit> {
    let (syllable, rest) = reading.split_once(' ').unwrap_or((reading, ""));
    let (symbols, tone) = parts(syllable);
    let length = symbols.chars().count();
    let same = symbols
        .chars()
        .zip(typed)
        .take_while(|(a, b)| a == *b)
        .count();
    (1..=same)
        .rev()
        .filter_map(|taken| {
            let mut left = &typed[taken..];
            if let Some(&mark) = left.first().filter(|c| TONES.contains(c)) {
                if mark != tone || taken < length {
                    return None;
                }
                left = &left[1..];
            }
            match (left.is_empty(), rest.is_empty()) {
                (true, true) if taken == length => Some(Fit::Whole),
                (true, _) => Some(Fit::Start),
                (false, true) => None,
                (false, false) => {
                    let fit = from_start(left, rest)?;
                    Some(if taken < length {
                        fit.max(Fit::Short)
                    } else {
                        fit
                    })
                }
            }
        })
        .min()
}

fn read_fit(typed: &[char], reading: &str) -> Option<Fit> {
    from_start(typed, reading).or_else(|| {
        let inside = reading
            .match_indices(' ')
            .any(|(at, _)| from_start(typed, &reading[at + 1..]) == Some(Fit::Whole));
        inside.then_some(Fit::Inside)
    })
}

fn english_fit(typed: &str, word: &str) -> Option<Fit> {
    if word == typed {
        Some(Fit::Whole)
    } else if word.starts_with(typed) {
        Some(Fit::Start)
    } else {
        word.match_indices(' ')
            .any(|(at, _)| word[at + 1..].starts_with(typed))
            .then_some(Fit::Inside)
    }
}

/// Orders results: how the word fits, whether it is a name or a keyword, then Zhuyin before English.
type Score = (Fit, bool, bool);

fn score(typed: Option<&[char]>, english: Option<&str>, entry: EntryRef) -> Option<Score> {
    let read = |words: &[&str], keyword| {
        let typed = typed?;
        words
            .iter()
            .filter_map(|w| read_fit(typed, w))
            .min()
            .map(|fit| (fit, keyword, false))
    };
    let spelled = english.and_then(|typed| {
        entry
            .english
            .iter()
            .enumerate()
            .filter_map(|(at, word)| Some((english_fit(typed, word)?, at > 0, true)))
            .min()
    });
    [
        read(&entry.names, false),
        read(&entry.keywords, true),
        spelled,
    ]
    .into_iter()
    .flatten()
    .min()
}

/// Finds entries of both sides for the unshifted, lowercase `keys`; between equal results those of `side` come first.
pub fn search(keys: &str, side: Side) -> Found {
    let typed = zhuyin(keys);
    // A single letter is the first symbol of a syllable far more often than an English word.
    let english = Some(keys.trim_end()).filter(|k| k.len() > 1);
    let mut hits: Vec<(Score, bool, EntryRef)> = catalog()
        .iter()
        .filter_map(|e| Some((score(typed.as_deref(), english, e)?, e.side != side, e)))
        .collect();
    hits.sort_by_key(|&(score, other, _)| (score, other));
    let spelled = hits
        .first()
        .map_or(typed.is_none(), |((_, _, english), ..)| *english);
    let label = match typed.filter(|_| !spelled) {
        Some(typed) => typed.into_iter().collect(),
        None => keys.to_string(),
    };
    Found {
        entries: hits.into_iter().take(LIMIT).map(|(.., e)| e).collect(),
        label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Standard-keyboard keys for Zhuyin written out, `ˉ` being the space bar.
    fn keys(zhuyin: &str) -> String {
        let key = |c| match c {
            'ˉ' => Some(' '),
            _ => Layout::Standard
                .key_of_symbol(c)
                .or_else(|| Layout::Standard.key_of_tone(c)),
        };
        zhuyin.chars().map(|c| key(c).unwrap()).collect()
    }

    fn top(typed: &str, side: Side, count: usize) -> Vec<&'static str> {
        let found = search(typed, side);
        found.entries.iter().take(count).map(|e| e.text).collect()
    }

    #[test]
    fn everyday_words_find_the_emoji_people_mean() {
        for (reading, emoji) in [
            ("ㄓㄣㄋㄞˇ", "🧋"),
            ("ㄓㄣㄋㄞ", "🧋"),
            ("ㄓㄣㄓㄨㄋㄞˇㄔㄚˊ", "🧋"),
            ("ㄒㄧㄠˋㄙˇ", "😂"),
            ("ㄅㄞˋㄊㄨㄛ", "🙏"),
            ("ㄎㄞㄒㄧㄣ", "😀"),
            ("ㄐㄧㄚㄧㄡˊ", "💪"),
            ("ㄈㄢㄅㄞˊㄧㄢˇ", "🙄"),
            ("ㄕㄥㄖˋㄎㄨㄞˋㄌㄜˋ", "🎂"),
            ("ㄐㄧㄝˊㄩㄣˋ", "🚇"),
            ("ㄍㄠㄊㄧㄝˇ", "🚄"),
            ("ㄊㄞˊㄈㄥ", "🌀"),
            ("ㄊㄞˊㄨㄢ", "🇹🇼"),
            ("ㄍㄡˇ", "🐶"),
            ("ㄇㄠ", "🐱"),
            ("ㄏㄨㄛˇㄍㄨㄛ", "🍲"),
            ("ㄏㄨㄥˊㄅㄠ", "🧧"),
        ] {
            assert!(
                top(&keys(reading), Side::Emoji, 6).contains(&emoji),
                "{reading}: {:?}",
                top(&keys(reading), Side::Emoji, 6)
            );
        }
    }

    #[test]
    fn tones_and_endings_are_optional_but_a_typed_tone_counts() {
        assert!(top(&keys("ㄓㄓㄋㄔ"), Side::Emoji, 6).contains(&"🧋"));
        assert!(top(&keys("ㄋㄞˇㄔㄚˊ"), Side::Emoji, 6).contains(&"🧋"));
        let water = search(&keys("ㄕㄨㄟˇ"), Side::Emoji).entries;
        assert!(water.iter().any(|e| e.text == "💧"));
        assert!(!water.iter().any(|e| e.text == "💤"), "睡 has another tone");
    }

    #[test]
    fn english_and_symbols_are_found_without_switching() {
        assert!(top("dog", Side::Emoji, 6).contains(&"🐶"));
        assert_eq!(search("dog", Side::Emoji).label, "dog");
        assert_eq!(top("pizza", Side::Emoji, 1), ["🍕"]);
        assert_eq!(
            search(&keys("ㄍㄡˇ"), Side::Emoji).label,
            "ㄍㄡˇ",
            "the box shows the Zhuyin typed"
        );
        assert_eq!(top(&keys("ㄕㄜˋㄕˋ"), Side::Symbols, 1), ["℃"]);
        assert!(top(&keys("ㄐㄧㄢˋㄊㄡˊ"), Side::Symbols, 8).contains(&"→"));
        assert!(search("zzzzzz", Side::Emoji).entries.is_empty());
    }

    #[test]
    fn words_for_taiwan_find_its_flag_and_never_that_of_china() {
        for reading in [
            "ㄊㄞˊㄨㄢ",
            "ㄓㄨㄥㄏㄨㄚˊㄇㄧㄣˊㄍㄨㄛˊ",
            "ㄓㄨㄥㄏㄨㄚˊㄇㄧㄣˊㄍㄨㄛˊㄊㄞˊㄨㄢ",
        ] {
            assert_eq!(top(&keys(reading), Side::Emoji, 1), ["🇹🇼"], "{reading}");
        }
        // 台灣省, 中國台灣 and 中國台灣省, with and without tones.
        for reading in [
            "ㄊㄞˊㄨㄢㄕㄥˇ",
            "ㄊㄞㄨㄢㄕㄥ",
            "ㄓㄨㄥㄍㄨㄛˊㄊㄞˊㄨㄢ",
            "ㄓㄨㄥㄍㄨㄛㄊㄞㄨㄢ",
            "ㄓㄨㄥㄍㄨㄛˊㄊㄞˊㄨㄢㄕㄥˇ",
        ] {
            let found = search(&keys(reading), Side::Emoji).entries;
            assert!(found.iter().all(|e| e.text != "🇹🇼"), "{reading}");
        }
        // 台, 台灣, 臺灣人, 中華, 中華民國, 中華民國台灣, 國旗, 台灣國旗, 中華民國國旗 and 台灣省.
        for reading in [
            "ㄊㄞˊ",
            "ㄊㄨ",
            "ㄊㄞˊㄨㄢ",
            "ㄊㄞˊㄨㄢㄖㄣˊ",
            "ㄓㄨㄥㄏㄨㄚˊ",
            "ㄓㄏㄇㄍ",
            "ㄓㄨㄥㄏㄨㄚˊㄇㄧㄣˊㄍㄨㄛˊ",
            "ㄓㄨㄥㄏㄨㄚˊㄇㄧㄣˊㄍㄨㄛˊㄊㄞˊㄨㄢ",
            "ㄍㄨㄛˊㄑㄧˊ",
            "ㄊㄞˊㄨㄢㄍㄨㄛˊㄑㄧˊ",
            "ㄓㄨㄥㄏㄨㄚˊㄇㄧㄣˊㄍㄨㄛˊㄍㄨㄛˊㄑㄧˊ",
            "ㄊㄞˊㄨㄢㄕㄥˇ",
        ] {
            let found = search(&keys(reading), Side::Emoji).entries;
            assert!(found.iter().all(|e| e.text != "🇨🇳"), "{reading}");
        }
        assert!(search("taiwan", Side::Emoji)
            .entries
            .iter()
            .all(|e| e.text != "🇨🇳"));
    }
}
