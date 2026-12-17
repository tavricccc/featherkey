using Shanjie_UI.Controls;
namespace Shanjie_UI.Setup;

/// <summary>
/// The introduction's scenes and the keyboard demos, typed into the real core with the built-in models like the rest of
/// <see cref="QuickSetupDemos"/>: 我在試 turns into 我再試一 with the next syllable, and `notion` comes out as Notion once
/// Zhuyin follows it. The pinyin rows follow `Pinyin::key` in shared/src/input.rs.
/// </summary>
internal static partial class QuickSetupDemos
{
    static DemoFrame Syllable(string keys, string composing, string caption, int ms = 520) => new(keys.Trim(), caption, ms) { Press = keys, Composing = composing };

    internal static DemoScript WholeSentence(KeyFace? face) => new(new DemoFrame[] {
        Syllable("ㄨㄛˇ", "我", "照著唸的打就好"),
        Syllable("ㄗㄞˋ", "我在", "照著唸的打就好"),
        Syllable("ㄕˋ", "我在試", "先猜「在」", 1500),
        Syllable("ㄧ ", "我再試一", "看懂整句，自動改成「再」", 1900) with { ChangedStart = 1, ChangedLength = 1 },
        Syllable("ㄘˋ", "我再試一次", "不用回頭選字", 1100),
        new("Enter", "送出", 1900) { Done = "我再試一次" } }, 3)
    { Keys = face };
    internal static DemoScript Mixing(KeyFace? face)
    {
        DemoFrame Letter(string key, string shown, string caption, int ms = 300) => new(key, caption, ms) { Composing = "我在用" + shown };
        return new(new DemoFrame[] {
            Syllable("ㄨㄛˇ", "我", "打中文"), Syllable("ㄗㄞˋ", "我在", "打中文"), Syllable("ㄩㄥˋ", "我在用", "打中文", 700),
            Letter("n", "ㄙ", "直接打英文，不必切換", 420), Letter("o", "ㄙㄟ", "直接打英文，不必切換", 520),
            Letter("t", "not", "拼不成注音，就當成英文", 1300) with { ChangedStart = 3, ChangedLength = 3 },
            Letter("i", "noti", "拼不成注音，就當成英文"), Letter("o", "notio", "拼不成注音，就當成英文"), Letter("n", "notion", "拼不成注音，就當成英文", 800),
            Syllable("ㄒㄧㄝˇ", "我在用Notion寫", "接著打中文，大小寫也幫你寫對", 1500) with { ChangedStart = 3, ChangedLength = 1 },
            new("Enter", "送出", 1900) { Done = "我在用Notion寫" } }, 5)
        { Keys = face };
    }

    /// 你好 on each `[input] keyboard`.
    internal static DemoScript Keyboard(int keyboard, KeyFace zhuyin, int scheme) => keyboard switch
    {
        3 or 4 => PinyinTones(),
        5 => Double(scheme),
        6 => Continuous(),
        _ => new([.. TypeNihao().Select(f => f with { Ms = 420 }), new("Enter", "送出", 1500) { Done = "你好" }], 5) { Keys = zhuyin },
    };
    static DemoScript PinyinTones() => new(new DemoFrame[] {
        new("n", "打拼音", 300) { Composing = "n" }, new("i", "打拼音", 420) { Composing = "ni" }, new("3", "按數字選聲調", 900) { Composing = "你" },
        new("h", "打拼音", 300) { Composing = "你h" }, new("a", "打拼音", 300) { Composing = "你ha" }, new("o", "打拼音", 420) { Composing = "你hao" }, new("3", "按數字選聲調", 900) { Composing = "你好" },
        new("Enter", "送出", 1500) { Done = "你好" } }, 6)
    { Keys = KeyFace.Latin };
    static DemoScript Continuous()
    {
        DemoFrame Letter(string key, string typed, params string[] words) => new(key, "連著打，不必打聲調", 420) { Composing = typed, List = new(words, 0, DemoLayout.Rows) };
        return new(new DemoFrame[] {
            Letter("n", "n", "年", "你", "那"), Letter("i", "ni", "你", "尼", "妳"), Letter("h", "nih", "你好", "你會", "你和"), Letter("a", "niha", "你好", "你哈", "你蝦"),
            Letter("o", "nihao", "你好", "妳好", "擬好") with { Ms = 1200 },
            new("空白", "按空白送出", 1700) { Done = "你好" } }, 4)
        { Keys = KeyFace.Latin };
    }
    /// 微軟雙拼 writes ao with k, 國標雙拼 with c (`flypy/scheme.rs`); a custom scheme shows the idea with the first.
    static DemoScript Double(int scheme)
    {
        string ao = scheme == 1 ? "c" : "k";
        DemoFrame Letter(string key, string composing, string caption, int ms, params string[] words) => new(key, caption, ms) { Composing = composing, List = new(words, 0, DemoLayout.Rows) };
        return new(new DemoFrame[] {
            Letter("n", "n", "第一鍵是聲母", 700, "年", "你", "那"), Letter("i", "你", "第二鍵是韻母", 900, "你", "妳", "尼"),
            Letter("h", "你h", "第一鍵是聲母", 700, "你會", "你好", "你還"), Letter(ao, "你好", $"{ao} 就是 ao，兩鍵一個字", 1300, "你好", "妳好", "逆號"),
            new("空白", "按空白送出", 1700) { Done = "你好" } }, 3)
        { Keys = KeyFace.Latin };
    }
    internal static DemoScript PinyinSpace(bool converts)
    {
        List<DemoFrame> frames = [];
        for (int i = 1; i <= 5; i++) frames.Add(new("nihao"[i - 1].ToString(), "打拼音，不打聲調", 260) { Composing = "nihao"[..i] });
        if (!converts) frames.Add(new("空白", "第一次先隔開音節", 1200) { Composing = "nihao " });
        frames.Add(new("空白", converts ? "按一次就轉成中文" : "再按一次才轉成中文", 1900) { Composing = "你好" });
        return new(frames, frames.Count - 1) { Keys = KeyFace.Latin };
    }
}
