using Shanjie_UI.Controls;
namespace Shanjie_UI.Setup;

/// <summary>
/// The introduction's scenes, typed into the real core with the built-in models like the rest of
/// <see cref="QuickSetupDemos"/>: 我在試 turns into 我再試一 with the next syllable, and `notion` comes out as Notion once
/// Zhuyin follows it.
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
}
