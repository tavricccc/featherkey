//! Output-only Taiwan Traditional to Simplified conversion.
use std::{collections::HashMap, sync::OnceLock};

type Dictionary = HashMap<&'static str, &'static str>;

fn rows(source: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    source
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('\t'))
}

fn dictionary(source: &'static str) -> Dictionary {
    rows(source)
        .map(|(key, value)| (key, value.split_ascii_whitespace().next().unwrap()))
        .collect()
}

struct Table {
    entries: Dictionary,
    max_chars: usize,
}

impl Table {
    fn new(entries: Dictionary) -> Self {
        let max_chars = entries
            .keys()
            .map(|key| key.chars().count())
            .max()
            .unwrap_or_default();
        Self { entries, max_chars }
    }

    fn longest(&self, text: &str) -> Option<(usize, &'static str)> {
        text.char_indices()
            .take(self.max_chars)
            .filter_map(|(offset, ch)| {
                let end = offset + ch.len_utf8();
                self.entries.get(&text[..end]).map(|value| (end, *value))
            })
            .last()
    }

    fn convert(&self, mut text: &str, output: &mut String, fallback: Option<&Dictionary>) {
        while let Some(ch) = text.chars().next() {
            if let Some((len, value)) = self.longest(text) {
                output.push_str(value);
                text = &text[len..];
            } else {
                let len = ch.len_utf8();
                let character = &text[..len];
                output.push_str(
                    fallback
                        .and_then(|table| table.get(character).copied())
                        .unwrap_or(character),
                );
                text = &text[len..];
            }
        }
    }
}

struct TaiwanToSimplified {
    normalize: Table,
    variants: Table,
    phrases: Table,
    characters: Dictionary,
}

impl TaiwanToSimplified {
    fn new() -> Self {
        let mut variants = Dictionary::new();
        let source = include_str!("../text-data/opencc/TWVariants.txt");
        for (base, values) in rows(source) {
            for value in values.split_ascii_whitespace() {
                variants.entry(value).or_insert(base);
            }
        }
        for preference in source
            .lines()
            .filter_map(|line| line.strip_prefix("# @reverse-prefer:"))
        {
            let mut fields = preference.split_ascii_whitespace();
            if let Some(key) = fields.next() {
                variants.insert(key, fields.next().unwrap_or(key));
            }
        }
        variants.extend(dictionary(include_str!(
            "../text-data/opencc/TWVariantsRevPhrases.txt"
        )));
        let mut phrases = dictionary(include_str!("../text-data/opencc/TSPhrases.txt"));
        let mut characters = dictionary(include_str!("../text-data/opencc/TSCharacters.txt"));
        for (table, pair) in rows(include_str!(
            "../text-data/opencc/TaiwanToSimplifiedOverrides.txt"
        )) {
            let (key, value) = pair.split_once('\t').unwrap();
            match table {
                "TWVariantsRevPhrases" => variants.insert(key, value),
                "TSPhrases" => phrases.insert(key, value),
                "TSCharacters" => characters.insert(key, value),
                _ => unreachable!("unexpected conversion dictionary"),
            };
        }
        Self {
            normalize: Table::new(dictionary(include_str!(
                "../text-data/opencc/CJK_Compatibility_Ideographs.txt"
            ))),
            variants: Table::new(variants),
            phrases: Table::new(phrases),
            characters,
        }
    }

    fn convert(&self, text: &str) -> String {
        let mut normalized = String::with_capacity(text.len());
        self.normalize.convert(text, &mut normalized, None);
        let mut output = String::with_capacity(text.len());
        let mut variants = String::new();
        let mut emit = |span| {
            variants.clear();
            self.variants.convert(span, &mut variants, None);
            self.phrases
                .convert(&variants, &mut output, Some(&self.characters));
        };

        // OpenCC tw2s segments with TSPhrases before applying the two conversion groups.
        let mut start = 0;
        let mut offset = 0;
        while let Some(ch) = normalized[offset..].chars().next() {
            if let Some((len, _)) = self.phrases.longest(&normalized[offset..]) {
                emit(&normalized[start..offset]);
                emit(&normalized[offset..offset + len]);
                offset += len;
                start = offset;
            } else {
                offset += ch.len_utf8();
            }
        }
        emit(&normalized[start..]);
        output
    }
}

pub(crate) fn simplify(text: &str) -> String {
    static CONVERTER: OnceLock<TaiwanToSimplified> = OnceLock::new();
    if text.is_ascii() {
        return text.to_owned();
    }
    CONVERTER.get_or_init(TaiwanToSimplified::new).convert(text)
}

#[cfg(test)]
mod tests {
    use super::simplify;

    #[test]
    fn taiwan_output_preserves_english_and_applies_phrase_rules() {
        assert_eq!(
            simplify("Rust 臺灣著作著裝 3.14@"),
            "Rust 台湾著作着装 3.14@"
        );
        assert_eq!(simplify("原著"), "原著");
        assert_eq!(simplify("演算法"), "演算法");
        assert_eq!(simplify("著"), "着");
        for line in include_str!("../text-data/opencc/tw2s-testcases.tsv").lines() {
            let (input, expected) = line.split_once('\t').unwrap();
            assert_eq!(simplify(input), expected, "{input}");
        }
    }
}
