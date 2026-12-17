using Shanjie_UI.Controls;
namespace Shanjie_UI.Setup;

/// <summary>
/// The demos of the symbol and choosing questions, typed into the real core with the built-in models and the options of
/// windows/src/engine.rs. Home then ↓ opens 你好、妳好、你 in the Windows interaction (at the end ↓ lists the last character
/// alone), Space opens 你好、妳好、好 in the upstream one; the spaces are `spacing::apply`, the simplified text `simplify`.
/// </summary>
internal static partial class QuickSetupDemos
{
    static string[] NihaoList(bool windows) => windows ? ["你好", "妳好", "你"] : ["你好", "妳好", "好"];
    /// 你好 is typed: opens its list and moves to 妳好 the way this interaction and layout do.
    static DemoFrame[] OpenNihao(bool windows, DemoLayout layout)
    {
        int caret = windows ? 0 : -1;
        DemoFrame Listed(string key, string caption, int selected) => new(key, caption) { Composing = "你好", Caret = caret, List = new(NihaoList(windows), selected, layout) };
        var move = Listed(layout == DemoLayout.Row ? "→" : "↓", "移到想要的字", 1);
        return windows
            ? [new("Home", "游標移到詞的前面", 800) { Composing = "你好", Caret = 0 }, Listed("↓", "按 ↓ 打開選字", 0), move]
            : [Listed("空白", "按空白打開選字", 0), move];
    }
    internal static DemoScript Unchanged(string caption) => new(new DemoFrame[] { new("", caption, 2000) }, 0);

    internal static DemoScript MixShuangpin(bool on)
    {
        // `cpvi` on 微軟雙拼: 2 sends CP值 while the judgement is on.
        DemoFrame Letter(string key, string composing, int ms, params string[] words) => new(key, "照常打雙拼", ms) { Composing = composing, List = new(words, 0, DemoLayout.Rows) };
        string[] last = on ? ["寸止", "CP值", "存置"] : ["寸止", "存置", "村枝"];
        var frames = new List<DemoFrame> {
            Letter("c", "c", 420, "從", "次", "才"), Letter("p", "村", 420, "村", "存", "吋"), Letter("v", "村v", 420, "村莊", "村長", "存摺"),
            Letter("i", "寸止", 1900, last) with { Caption = on ? "清單裡也有英文詞" : "清單裡只有中文" } };
        if (on) frames.Add(new("2", "選起來就送出", 1800) { Done = "CP值" });
        return new(frames, 3) { Keys = KeyFace.Latin };
    }
    /// <param name="side">`shortcuts.shift_side`: 0 both, 1 left, 2 right.</param>
    internal static DemoScript ShiftSide(int side)
    {
        DemoFrame Tap(string key, bool switches, string mode) => switches
            ? new(key, mode == "A" ? "切到英文" : "切回中文", 1500) { Mode = mode }
            : new(key, "單按沒有反應", 1500);
        return new(new DemoFrame[] { Tap("左 Shift", side != 2, "A"), Tap("右 Shift", side != 1, side == 0 ? "中" : "A"), new("", side switch { 0 => "兩邊都能切換", 1 => "只有左邊會切換", _ => "只有右邊會切換" }, 1500) }, 2);
    }
    /// <param name="mixes">Whether this keyboard can write the English inside the composition; otherwise Shift switches for it.</param>
    internal static DemoScript Spacing(bool on, bool mixes)
    {
        string space = on ? " " : "", caption = on ? "送出時自動加上空格" : "照打的送出，不加空格";
        if (mixes) return new(new DemoFrame[] {
            new("", "中英文寫在一起", 1500) { Composing = "我在用Notion寫" },
            new("Enter", caption, 2400) { Done = $"我在用{space}Notion{space}寫" } }, 1);
        string typed = "我在用" + space;
        var frames = new List<DemoFrame> { new("", "先打中文", 900) { Done = "我在用" }, new("Shift", "切到英文", 800) { Done = "我在用", Mode = "A" } };
        foreach (char c in "Notion") { typed += c; frames.Add(new(c.ToString(), on ? "英文前面自動加上空格" : "照打的送出，不加空格", 300) { Done = typed }); }
        frames.Add(new("Shift", "切回中文", 800) { Done = typed, Mode = "中" });
        frames.Add(new("", caption, 2200) { Done = typed + space + "寫" });
        return new(frames, frames.Count - 1);
    }
    internal static DemoScript Punctuation(bool exclamationFull, bool questionFull)
    {
        DemoFrame Mark(string key, string composing, bool full) => new("Shift＋" + key, full ? "全形，和中文字一樣寬" : "半形，和英文一樣窄", 1500) { Composing = composing };
        string first = "太好了" + (exclamationFull ? "！" : "!"), second = first + (questionFull ? "？" : "?");
        return new(new DemoFrame[] {
            Syllable("ㄊㄞˋ", "太", "打注音", 420), Syllable("ㄏㄠˇ", "太好", "打注音", 420), Syllable("ㄌㄜ˙", "太好了", "打注音", 700),
            Mark("1", first, exclamationFull), Mark("/", second, questionFull),
            new("Enter", "送出", 1500) { Done = second } }, 4);
    }
    internal static DemoScript Output(bool simplified) => new(new DemoFrame[] {
        new("", simplified ? "打字和選字時都是正體" : "打字", 1700) { Composing = Sentence },
        new("Enter", simplified ? "送出時轉成簡體" : "照選的字送出", 2400) { Done = simplified ? "今天天气很好" : Sentence } }, 1);

    internal static DemoScript Layout(bool horizontal, bool windows, int keyboard)
    {
        var layout = horizontal ? DemoLayout.Row : DemoLayout.Rows;
        string caption = horizontal ? "排成一列，用 ← → 移動" : "一行一個，用 ↑ ↓ 移動";
        if (keyboard >= 5)
        {
            DemoFrame Listed(string key, string text, int selected) => new(key, text, 1600) { Composing = keyboard == 6 ? "nihao" : "你好", List = new(["你好", "妳好", keyboard == 6 ? "擬好" : "逆號"], selected, layout) };
            return new(new DemoFrame[] { Listed("", "邊打邊列出候選字", 0), Listed(horizontal ? "→" : "↓", caption, 1), new("空白", "按空白送出", 1600) { Done = "妳好" } }, 1);
        }
        var open = OpenNihao(windows, layout);
        return new([.. TypeNihao(), .. open[..^1], open[^1] with { Caption = caption, Ms = 1700 }, new("Enter", "選好了", 1500) { Composing = "妳好" }], TypeNihao().Count + open.Length - 1);
    }
    /// 1 picks what is listed first and keeps composing; then the core's words after 生日, picked with Shift and a digit.
    internal static DemoScript Associations(bool on, bool windows, bool horizontal)
    {
        var layout = horizontal ? DemoLayout.Row : DemoLayout.Rows;
        List<DemoFrame> frames = [
            Syllable("ㄕㄥ", "生", "打注音", 420), Syllable("ㄖˋ", "生日", "打注音", 600),
            new(windows ? "↓" : "空白", "打開選字") { Composing = "生日", List = new(windows ? ["日", "馹"] : ["生日", "日", "馹"], 0, layout) },
            new("1", on ? "選好字，接著列出後面的詞" : "選好字就繼續打", 1900) { Composing = "生日", List = on ? new(["快樂", "禮物", "蛋糕"], 0, layout) { Shifted = true } : null }];
        if (on) frames.Add(new("Shift＋1", "直接接在後面", 1900) { Done = "生日快樂" });
        return new(frames, 3);
    }
    /// 老師請朋友 typed as ㄌㄠˇ ㄙ ㄑㄧㄥˇ ㄆㄣˊ ㄧㄡˇ. Double Pinyin shows its list, where 吃飯 comes third.
    internal static DemoScript Fuzzy(FuzzyChoice choice, bool shuangpin)
    {
        bool nasal = choice is FuzzyChoice.Nasal or FuzzyChoice.Both, retroflex = choice is FuzzyChoice.Retroflex or FuzzyChoice.Both;
        if (shuangpin)
        {
            DemoFrame Word(string key, string composing, string caption, int ms, params string[] words) => new(key, caption, ms) { Composing = composing, List = new(words, 0, DemoLayout.Rows) };
            return new(new DemoFrame[] {
                Word("pen", "噴", "把 peng 打成 pen", 800, "噴", "盆", "湓"),
                nasal ? Word("you", "朋友", "還是找得到「朋友」", 1900, "朋友", "噴油", "盆友") : Word("you", "噴油", "找不到「朋友」", 1900, "噴油", "盆友", "噴"),
                Word("ci", "次", "把 chi 打成 ci", 800, "次", "此", "刺"),
                retroflex ? Word("fan", "此番", "還是找得到「吃飯」", 1900, "此番", "辭範", "吃飯") : Word("fan", "此番", "找不到「吃飯」", 1900, "此番", "辭範", "次") }, retroflex && !nasal ? 3 : 1);
        }
        string teacher = retroflex ? "老師" : "老司", asked = (retroflex ? "老師" : "老斯") + "請", friend = nasal ? "朋友" : retroflex ? "盆友" : "盆有";
        string result = choice switch { FuzzyChoice.Both => "兩組都放寬，還是「老師請朋友」", FuzzyChoice.Nasal => "ㄆㄣˊ 也找得到「朋」", FuzzyChoice.Retroflex => "ㄙ 也找得到「師」", _ => "照打的音找字" };
        return new(new DemoFrame[] {
            Syllable("ㄌㄠˇ", "老", "想打「老師請朋友」", 900), Syllable("ㄙ", teacher, "把 ㄕ 打成 ㄙ", 1200), Syllable("ㄑㄧㄥˇ", asked, "繼續打", 600),
            Syllable("ㄆㄣˊ", asked + "盆", "把 ㄆㄥˊ 打成 ㄆㄣˊ", 1200), Syllable("ㄧㄡˇ", asked + friend, result, 2400) }, 4);
    }
    /// 妝棉 is in the beauty pack only.
    internal static DemoScript WordPack(bool on, int keyboard)
    {
        string caption = on ? "詞包裡有這個詞，一次就對" : "一般詞庫沒有「妝棉」";
        if (keyboard < 5) return new(new DemoFrame[] {
            Syllable("ㄓㄨㄤ", "裝", "打「妝棉」", 900), Syllable("ㄇㄧㄢˊ", on ? "妝棉" : "裝眠", caption, 2400) }, 1);
        bool continuous = keyboard == 6;
        string[] words = (on, continuous) switch { (true, false) => ["妝棉", "狀面", "壯麵"], (false, false) => ["莊面", "狀面", "壯麵"], (true, true) => ["妝棉", "莊面", "裝免"], _ => ["莊面", "裝免", "裝面"] };
        return new(new DemoFrame[] {
            new("zhuang", "打「妝棉」", 1000) { Composing = continuous ? "zhuang" : "裝", List = new(continuous ? ["裝", "莊", "狀"] : ["裝", "莊", "撞"], 0, DemoLayout.Rows) },
            new("mian", caption, 2400) { Composing = continuous ? "zhuangmian" : words[0], List = new(words, 0, DemoLayout.Rows) } }, 1);
    }
}
