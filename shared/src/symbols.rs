//! The symbol pages of the panel. Every symbol is one Unicode scalar value; `scripts/make-panel-catalog.py` reads
//! this list, so run it after a change.

/// One page of the symbol panel.
pub struct Category {
    pub name: &'static str,
    pub symbols: &'static str,
}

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

/// `U+2192` style code point label.
pub fn code_point(symbol: char) -> String {
    format!("U+{:04X}", symbol as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_page_repeats_a_symbol() {
        for category in &CATEGORIES {
            let symbols: Vec<char> = category.symbols.chars().collect();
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
}
