//! The symbol panel's catalog and its recently used list. Every symbol is one Unicode scalar value.

/// One page of the symbol panel.
pub struct Category {
    pub name: &'static str,
    pub symbols: &'static str,
}

/// Most symbols a page shows; the panel's grid holds this many without scrolling.
pub const PAGE_CAPACITY: usize = 90;
/// Recently used symbols kept, newest first.
pub const RECENT_LIMIT: usize = PAGE_CAPACITY;

pub const CATEGORIES: [Category; 12] = [
    Category {
        name: "標點",
        symbols: "，。、；：？！…‥—～·•‧＂＇“”‘’＿｜／＼＆＠＃＊※§¶†‡〃々〆¡¿",
    },
    Category {
        name: "括號",
        symbols: "（）［］｛｝「」『』《》〈〉【】〔〕〖〗〘〙〚〛﹁﹂﹃﹄︵︶︷︸︹︺︻︼︽︾︿﹀",
    },
    Category {
        name: "箭頭",
        symbols: "←↑→↓↔↕↖↗↘↙⇐⇑⇒⇓⇔⇕⇖⇗⇘⇙↩↪↺↻⇄⇅⇆⇇⇈⇉⇊➔➜➤↞↠↢↣↤↦↰↱↲↳↴↵",
    },
    Category {
        name: "數學",
        symbols: "＋－×÷＝≠≈≡≤≥＜＞≦≧±∓√∛∞∝∑∏∫∬∮∂∇∆∀∃∅∈∉∋⊂⊃⊆⊇∩∪∧∨¬⊕⊗⊥∠∟⊿∴∵∶∷⁄½⅓⅔¼¾⅛⁰¹²³⁴⁵⁶⁷⁸⁹₀₁₂₃₄₅₆₇₈₉",
    },
    Category {
        name: "貨幣",
        symbols: "＄￠￡￥￦$¢£¥€₩₹₽₺₫₱₦₴₸₪฿₿¤",
    },
    Category {
        name: "單位與字母式",
        symbols: "℃℉°′″‰‱㎎㎏㎜㎝㎞㎡㏄㎖㎗㎘㎥㏎㎐㎑㎒㎓㎾㏈№℡™©®℗℠Å℮ℓ㏇㍱",
    },
    Category {
        name: "編號",
        symbols: "①②③④⑤⑥⑦⑧⑨⑩⑪⑫⑬⑭⑮⑯⑰⑱⑲⑳⑴⑵⑶⑷⑸⑹⑺⑻⑼⑽⑾⑿⒀⒁⒂⒃⒄⒅⒆⒇㈠㈡㈢㈣㈤㈥㈦㈧㈨㈩ⅠⅡⅢⅣⅤⅥⅦⅧⅨⅩⅪⅫⅰⅱⅲⅳⅴⅵⅶⅷⅸⅹ❶❷❸❹❺❻❼❽❾❿",
    },
    Category {
        name: "圖形與記號",
        symbols: "○●◎◇◆□■△▲▽▼☆★◁◀▷▶◯◐◑◒◓◢◣◤◥▧▨▩♠♡♢♣♤♥♦♧♩♪♫♬✓✔✗✘☐☒✦✧❖☎☏✉✈♀♂",
    },
    Category {
        name: "框線",
        symbols: "─│┌┐└┘├┤┬┴┼━┃┏┓┗┛┣┫┳┻╋═║╔╗╚╝╠╣╦╩╬╭╮╯╰╱╲╳▁▂▃▄▅▆▇█▏▎▍▌▋▊▉░▒▓",
    },
    Category {
        name: "希臘與拉丁",
        symbols: "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩαβγδεζηθικλμνξοπρστυφχψωàáâäãåæçèéêëìíîïñòóôöõøœßùúûüýÿ",
    },
    Category {
        name: "注音",
        symbols: "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦㄧㄨㄩˉˊˇˋ˙ㄪㄫㄬ",
    },
    Category {
        name: "全形英數",
        symbols: "０１２３４５６７８９ＡＢＣＤＥＦＧＨＩＪＫＬＭＮＯＰＱＲＳＴＵＶＷＸＹＺａｂｃｄｅｆｇｈｉｊｋｌｍｎｏｐｑｒｓｔｕｖｗｘｙｚ",
    },
];

fn known(symbol: char) -> bool {
    CATEGORIES.iter().any(|c| c.symbols.contains(symbol))
}

/// Moves `symbol` to the front of the recently used list.
pub fn remember(recent: &mut Vec<char>, symbol: char) {
    recent.retain(|&c| c != symbol);
    recent.insert(0, symbol);
    recent.truncate(RECENT_LIMIT);
}

/// Reads a saved list, keeping only catalog symbols once each, so a damaged file shows nothing unexpected.
pub fn parse_recent(text: &str) -> Vec<char> {
    let mut recent = Vec::new();
    for symbol in text.chars().filter(|&c| known(c)) {
        if !recent.contains(&symbol) && recent.len() < RECENT_LIMIT {
            recent.push(symbol);
        }
    }
    recent
}

pub fn format_recent(recent: &[char]) -> String {
    recent.iter().collect()
}

/// `U+2192` style code point label.
pub fn code_point(symbol: char) -> String {
    format!("U+{:04X}", symbol as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_fits_the_grid_without_duplicates() {
        for category in &CATEGORIES {
            let symbols: Vec<char> = category.symbols.chars().collect();
            assert!(
                !symbols.is_empty() && symbols.len() <= PAGE_CAPACITY,
                "{}",
                category.name
            );
            assert!(
                symbols
                    .iter()
                    .all(|c| !c.is_whitespace() && !c.is_control()),
                "{}",
                category.name
            );
            let mut unique = symbols.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(
                unique.len(),
                symbols.len(),
                "{} repeats a symbol",
                category.name
            );
        }
    }

    #[test]
    fn recent_symbols_stay_unique_newest_first_and_bounded() {
        let mut recent = Vec::new();
        for symbol in ['→', '①', '→', '℃'] {
            remember(&mut recent, symbol);
        }
        assert_eq!(recent, ['℃', '→', '①']);
        assert_eq!(parse_recent(&format_recent(&recent)), recent);
        assert_eq!(
            parse_recent("→a→\n①"),
            ['→', '①'],
            "unknown and repeated entries are dropped"
        );
        let all: String = CATEGORIES.iter().map(|c| c.symbols).collect();
        for symbol in all.chars() {
            remember(&mut recent, symbol);
        }
        assert_eq!(recent.len(), RECENT_LIMIT);
        assert_eq!(parse_recent(&all).len(), RECENT_LIMIT);
        assert_eq!(code_point('→'), "U+2192");
        assert_eq!(code_point('$'), "U+0024");
    }
}
