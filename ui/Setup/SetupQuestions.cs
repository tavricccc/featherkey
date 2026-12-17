using Shanjie_UI.Controls;
using Shanjie_UI.ViewModels;
namespace Shanjie_UI.Setup;

internal enum SetupChapter { Meet, Keyboard, Languages, Choosing, Appearance, Finish }
/// What shows the chosen answer of a question without a typing demo.
internal enum SetupPreview { Candidates, Window }
/// <summary>One choice of the initial setup: its words, its answers and the demo of the chosen one.</summary>
internal sealed class SetupQuestion
{
    internal required string Key, Topic;
    internal required SetupChapter Chapter;
    /// Asked on the short way too.
    internal bool Quick;
    internal required Func<string> Title, Lead;
    internal required Func<string[]> Options;
    internal required Func<int, string> Describe;
    internal required Func<int> Read;
    internal required Action<int> Write;
    /// The typing demo of the answer, or <see cref="Preview"/> for one about the look.
    internal Func<DemoScript>? Script;
    internal SetupPreview Preview;
    /// A colour beside each option.
    internal Func<Windows.UI.Color[]>? Swatches;
    internal Func<string?> Note = () => null;
    internal Func<bool> Enabled = () => true;
    internal string Shown => Options()[Math.Clamp(Read(), 0, Options().Length - 1)];
}

/// <summary>The questions in order. Later ones depend on earlier answers, so the list is made again after each answer.</summary>
internal sealed partial class SetupQuestions(QuickSetupDraft draft)
{
    internal IEnumerable<SetupQuestion> All() => [.. Keyboards(), Template(), .. Languages(), .. Choosing(), .. Appearance()];
    internal string TemplateName => draft.Template switch { QuickTemplate.Shanjie => "空白選字風格", QuickTemplate.Windows => "微軟注音風格", _ => "你現在的設定" };
    internal static string ChapterName(SetupChapter chapter) => chapter switch
    {
        SetupChapter.Meet => "認識輕羽",
        SetupChapter.Keyboard => "鍵盤與打字",
        SetupChapter.Languages => "中英文與符號",
        SetupChapter.Choosing => "選字",
        SetupChapter.Appearance => "外觀",
        _ => "完成",
    };
    /// The face of the small keyboard in scenes typed in Zhuyin; none for someone who types pinyin.
    internal KeyFace? ZhuyinFace => !draft.IsZhuyin ? null : draft.IsEten ? KeyFace.Eten : KeyFace.Standard;

    static readonly (int Value, string Name, string Description)[] Layouts = [
        (0, "跟隨輸入法清單", "標準和倚天都裝了，用 Win＋空白鍵選到哪個就用哪個。"),
        (1, "標準注音", "鍵盤上印的那種，ㄅ 在數字 1。"),
        (2, "倚天注音", "多數注音和英文發音相近，ㄅ 在 B、ㄆ 在 P。"),
        (6, "漢語拼音，連著打", "不必打聲調，打完一句按空白送出。"),
        (3, "漢語拼音，加聲調", "每個字後面按 1–5 選聲調。"),
        (5, "雙拼", "每個字固定兩鍵。"),
        (4, "臺灣拼音（通用拼音）", "每個字後面按 1–5 選聲調。")];
    IEnumerable<SetupQuestion> Keyboards()
    {
        bool bothInstalled = QuickSetupDraft.BothZhuyinInstalled;
        bool bothListed = QuickSetupDraft.BothZhuyinListed;
        int only = draft.IsEten ? 2 : 1;
        int Shown() => !bothListed && draft.IsZhuyin ? (draft.Keyboard == 0 ? only : draft.Keyboard) : draft.Keyboard;
        int started = Shown();
        var offered = Layouts.Where(l => l.Value switch { 0 => bothListed, 1 or 2 => bothInstalled || l.Value == only, 4 => started == 4, _ => true }).ToArray();
        yield return new SetupQuestion
        {
            Key = "keyboard",
            Chapter = SetupChapter.Keyboard,
            Quick = true,
            Topic = "鍵盤配置",
            Title = () => "你用哪種鍵盤？",
            Lead = () => "右邊用同一個「你好」示範每種打法。",
            Options = () => offered.Select(l => l.Name).ToArray(),
            Describe = i => offered[i].Description,
            Read = () => Array.FindIndex(offered, l => l.Value == Shown()),
            Write = i => draft.Keyboard = !bothInstalled && offered[i].Value is 1 or 2 ? 0 : offered[i].Value,
            Note = () => bothInstalled ? null : $"要用{(only == 1 ? "倚天" : "標準")}注音，先在 Windows 設定的輸入法清單加入它。",
            Script = () => QuickSetupDemos.Keyboard(Shown(), draft.IsEten ? KeyFace.Eten : KeyFace.Standard, draft.ShuangpinScheme),
        };
        if (draft.Keyboard == 5) yield return new SetupQuestion
        {
            Key = "shuangpin",
            Chapter = SetupChapter.Keyboard,
            Quick = true,
            Topic = "雙拼方案",
            Title = () => "用哪一種雙拼？",
            Lead = () => "差別在每個韻母放在哪一鍵。",
            Options = () => SettingsViewModel.CustomShuangpinExists ? ["微軟雙拼", "國標雙拼", "自訂方案"] : ["微軟雙拼", "國標雙拼"],
            Describe = i => i switch { 0 => "Windows 內建的雙拼，ao 在 K。", 1 => "國家標準 GB/T 34947，ao 在 C。", _ => "你匯入過的方案。" },
            Read = () => draft.ShuangpinScheme,
            Write = i => draft.ShuangpinScheme = i,
            Note = () => "小鶴等其他方案，設定完再到「鍵盤配置」匯入。",
            Script = () => QuickSetupDemos.Keyboard(5, KeyFace.Latin, draft.ShuangpinScheme),
        };
        if (draft.Keyboard is 3 or 4) yield return new SetupQuestion
        {
            Key = "pinyin-space",
            Chapter = SetupChapter.Keyboard,
            Topic = "拼音的空白鍵",
            Title = () => "沒打聲調時，空白怎麼用？",
            Lead = () => "打了聲調的字會直接轉換，不受影響。",
            Options = () => ["按兩次才轉換", "按一次就轉換"],
            Describe = i => i == 0 ? "第一次空白隔開音節，再按一次才轉成中文。" : "少按一次，不能用空白隔開音節。",
            Read = () => draft.PinyinSpaceConverts ? 1 : 0,
            Write = i => draft.PinyinSpaceConverts = i == 1,
            Script = () => QuickSetupDemos.PinyinSpace(draft.PinyinSpaceConverts),
        };
    }
    /// Picking a template starts a new settings file from it, so an upgrader is told what stays and what goes back.
    SetupQuestion Template()
    {
        QuickTemplate[] templates = draft.HadSettings ? [QuickTemplate.Shanjie, QuickTemplate.Windows, QuickTemplate.Keep] : [QuickTemplate.Shanjie, QuickTemplate.Windows];
        return new SetupQuestion
        {
            Key = "template",
            Chapter = SetupChapter.Keyboard,
            Quick = true,
            Topic = "打字方式",
            Title = () => "你習慣怎麼打字？",
            Lead = () => draft.HadSettings ? "換一種打字方式，或保留現在的設定。" : "先挑一種順手的，接下來每一步都還能微調。",
            Options = () => templates.Select(t => t switch { QuickTemplate.Shanjie => "空白選字風格", QuickTemplate.Windows => "微軟注音風格", _ => "保留我現在的設定" }).ToArray(),
            Describe = i => templates[i] switch
            {
                QuickTemplate.Shanjie => "按空白打開選字，選好字還能接著打，打字時會預測下一個詞。與善解輸入法的預設相同。",
                QuickTemplate.Windows => "按鍵跟 Windows 內建注音差不多：按 ↓ 打開選字，選好再按 Enter 送出，打字時不預測。",
                _ => "不套用範本，只改接下來你動到的項目。",
            },
            Read = () => Array.IndexOf(templates, draft.Template),
            Write = i => draft.Choose(templates[i]),
            Note = () => !draft.HadSettings ? null : draft.Template != QuickTemplate.Keep
                ? "選範本會換成一份新的設定：語言模型、詞包、個人詞典檔、鍵盤配置和聊天 App 清單會留著，外觀、字級、模糊音等其他調整回到範本的預設。原本的設定檔會先備份。"
                : "你的詞庫和學到的字都不會受影響。",
            Script = () => draft.Template == QuickTemplate.Keep ? QuickSetupDemos.Keep() : QuickSetupDemos.Template(draft.Template == QuickTemplate.Windows),
        };
    }
}
