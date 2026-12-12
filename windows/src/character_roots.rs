use std::sync::OnceLock;

const ROOTS: [char; 26] = [
    '日', '月', '金', '木', '水', '火', '土', '竹', '戈', '十', '大', '中', '一', '弓', '人', '心',
    '手', '口', '尸', '廿', '山', '女', '田', '難', '卜', '重',
];

type Forward = Vec<(u32, bool, char)>;

struct Index {
    by_character: Vec<(char, bool, u32)>,
    by_code: Forward,
    by_quick: Forward,
}

impl Index {
    fn get() -> &'static Self {
        static INDEX: OnceLock<Index> = OnceLock::new();
        INDEX.get_or_init(|| {
            let mut index = Self {
                by_character: Vec::new(),
                by_code: Vec::new(),
                by_quick: Vec::new(),
            };
            for line in include_str!("../text-data/cangjie.tsv").lines() {
                let mut row = line.split('\t');
                let character = row.next().unwrap().chars().next().unwrap();
                let code = row
                    .next()
                    .unwrap()
                    .bytes()
                    .fold(0, |code, letter| code * 27 + u32::from(letter - b'A' + 1));
                let other_plane = row.next().unwrap() == "0";
                index.by_character.push((character, other_plane, code));
                index.by_code.push((code, other_plane, character));
                index
                    .by_quick
                    .push((quick_code(code), other_plane, character));
            }
            index.by_character.sort_unstable();
            index.by_code.sort_unstable();
            index.by_quick.sort_unstable();
            index
        })
    }
}

fn quick_code(mut code: u32) -> u32 {
    if code < 27 {
        return code;
    }
    let last = code % 27;
    while code >= 27 {
        code /= 27;
    }
    code * 27 + last
}

fn root_names(mut code: u32) -> String {
    let mut roots = Vec::new();
    while code > 0 {
        roots.push(ROOTS[(code % 27 - 1) as usize]);
        code /= 27;
    }
    roots.into_iter().rev().collect()
}

pub(crate) fn describe(text: &str, quick: bool) -> Option<String> {
    if text.is_ascii() {
        return None;
    }
    let mut items = Vec::new();
    let rows = &Index::get().by_character;
    for character in text.chars() {
        let first = rows.partition_point(|&(value, _, _)| value < character);
        let Some(&(_, _, code)) = rows.get(first).filter(|row| row.0 == character) else {
            continue;
        };
        let item = format!(
            "{character} → {}",
            root_names(if quick { quick_code(code) } else { code })
        );
        if !items.contains(&item) {
            items.push(item);
        }
        if items.len() == 4 {
            break;
        }
    }
    (!items.is_empty()).then(|| items.join("　"))
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct RootMatches {
    pub characters: Vec<char>,
    pub has_more: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RootFocus {
    Original,
    Match(usize),
}

pub(crate) fn lookup(text: &str, quick: bool) -> Option<RootMatches> {
    let mut code = 0;
    let mut length = 0;
    for root in text.chars() {
        let digit = ROOTS.iter().position(|&value| value == root)? as u32;
        length += 1;
        if length > if quick { 2 } else { 5 } {
            return None;
        }
        code = code * 27 + digit + 1;
    }
    // A single root is also an ordinary character (人, 中, 心); typing one must not open the lookup.
    if length < 2 {
        return None;
    }
    let index = Index::get();
    let rows = if quick {
        &index.by_quick
    } else {
        &index.by_code
    };
    let first = rows.partition_point(|&(value, _, _)| value < code);
    let mut matches = Vec::new();
    for &(_, _, character) in rows[first..].iter().take_while(|row| row.0 == code) {
        if !matches.contains(&character) {
            matches.push(character);
        }
        if matches.len() == 13 {
            break;
        }
    }
    let has_more = matches.len() > 12;
    matches.truncate(12);
    (!matches.is_empty()).then_some(RootMatches { characters: matches, has_more })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_up_root_names_in_both_directions() {
        assert_eq!(describe("明", false).as_deref(), Some("明 → 日月"));
        assert_eq!(lookup("日月", false).unwrap().characters, ['明', '冐']);
        assert!(lookup("日月", true).unwrap().characters.contains(&'明'));
        assert!(lookup("日月光", false).is_none());
        assert!(lookup("人", false).is_none() && lookup("人", true).is_none());
        assert_eq!(describe("Aa123", false), None);
        assert_eq!(describe("語", true).as_deref(), Some("語 → 卜口"));
        assert!(lookup("日月木", true).is_none());
    }
}
