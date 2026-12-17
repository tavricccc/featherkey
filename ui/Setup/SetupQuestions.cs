using Shanjie_UI.Controls;
using Shanjie_UI.ViewModels;
namespace Shanjie_UI.Setup;

internal enum SetupChapter { Meet, Keyboard, Languages, Choosing, Finish }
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
    internal required Func<DemoScript> Script;
    internal Func<string?> Note = () => null;
    internal Func<bool> Enabled = () => true;
    internal string Shown => Options()[Math.Clamp(Read(), 0, Options().Length - 1)];
}

/// <summary>The questions in order. Later ones depend on earlier answers, so the list is made again after each answer.</summary>
internal sealed class SetupQuestions(QuickSetupDraft draft)
{
    internal IEnumerable<SetupQuestion> All() => [.. Keyboards(), Template(), .. Details()];
    internal string TemplateName => draft.Template switch { QuickTemplate.Shanjie => "空白選字風格", QuickTemplate.Windows => "微軟注音風格", _ => "你現在的設定" };
    internal static string ChapterName(SetupChapter chapter) => chapter switch
    {
        SetupChapter.Meet => "認識輕羽",
        SetupChapter.Keyboard => "鍵盤與打字",
        SetupChapter.Languages => "中英文",
        SetupChapter.Choosing => "選字",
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
        // With one Zhuyin layout installed, following the list and naming that layout are the same; the list stays in charge.
        bool both = QuickSetupDraft.BothZhuyinInstalled;
        int only = draft.IsEten ? 2 : 1;
        int Shown() => !both && draft.IsZhuyin ? only : draft.Keyboard;
        int started = Shown();
        var offered = Layouts.Where(l => l.Value switch { 0 => both, 1 or 2 => both || l.Value == only, 4 => started == 4, _ => true }).ToArray();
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
            Write = i => draft.Keyboard = !both && offered[i].Value is 1 or 2 ? 0 : offered[i].Value,
            Note = () => both ? null : $"要用{(only == 1 ? "倚天" : "標準")}注音，先在 Windows 設定的輸入法清單加入它。",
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
            Note = () => draft.HadSettings && draft.Template != QuickTemplate.Keep
                ? "選範本會換成一份新的設定：語言模型、詞包、個人詞典檔、鍵盤配置和聊天 App 清單會留著，外觀、字級、模糊音等其他調整回到範本的預設。原本的設定檔會先備份。"
                : "你的詞庫和學到的字都不會受影響。",
            Script = () => draft.Template == QuickTemplate.Keep ? QuickSetupDemos.Keep() : QuickSetupDemos.Template(draft.Template == QuickTemplate.Windows),
        };
    }
    /// The words are checked against what each key does in `windows/src/tsf/keys.rs` and the help in SettingsViewModel.
    IEnumerable<SetupQuestion> Details()
    {
        if (draft.IsZhuyin)
        {
            // Off is only ever the person's own earlier choice; it stays until another option is picked.
            MixChoice[] mixes = draft.SupportsAutomatic ? [MixChoice.Automatic, MixChoice.RawKeys] : [MixChoice.Off, MixChoice.RawKeys];
            // Without the automatic judgement the stored upstream flag does nothing, so it reads as off.
            MixChoice Shown() => draft.Mix switch { MixChoice.Automatic when !draft.SupportsAutomatic => MixChoice.Off, var mix => mix };
            if (!mixes.Contains(Shown())) mixes = [.. mixes, Shown()];
            yield return new SetupQuestion
            {
                Key = "mix",
                Chapter = SetupChapter.Languages,
                Quick = true,
                Topic = "中英文混著打",
                Title = () => "中英文要怎麼混著打？",
                Lead = () => "打中文時夾幾個英文字，可以不必先切換。",
                Options = () => mixes.Select(m => m switch { MixChoice.Automatic => "自動判斷", MixChoice.RawKeys => SettingsViewModel.RawKeyMixingName, _ => draft.SupportsAutomatic ? "維持關閉" : "不混打" }).ToArray(),
                Describe = i => mixes[i] switch
                {
                    MixChoice.Automatic => "平常打注音；拼不成注音時，那段自動變回英文，馬上按 Esc 可以變回注音。",
                    MixChoice.RawKeys => "先顯示你按的字母，旁邊提示注音；按聲調變中文，按 Enter 留英文。會固定開啟組字面板。",
                    _ => draft.SupportsAutomatic ? "你現在關閉了混打，這裡不會改動。" : "照常打注音，要打英文先切換。",
                },
                Note = () => draft.SupportsAutomatic ? null : "目前的鍵盤配置用不到自動判斷，想混打請選" + SettingsViewModel.RawKeyMixingName + "。",
                Read = () => Array.IndexOf(mixes, Shown()),
                Write = index => { if (mixes[index] is MixChoice.Automatic or MixChoice.RawKeys) draft.Mix = mixes[index]; else if (!draft.SupportsAutomatic) draft.Mix = MixChoice.Automatic; },
                Script = () => Shown() switch { MixChoice.RawKeys => QuickSetupDemos.MixRawKeys(), MixChoice.Automatic => QuickSetupDemos.MixAutomatic(), _ => QuickSetupDemos.MixUnchanged() },
            };
        }
        yield return new SetupQuestion
        {
            Key = "shift",
            Chapter = SetupChapter.Languages,
            Quick = true,
            Topic = "單按 Shift",
            Title = () => "要用 Shift 切換中英嗎？",
            Lead = () => "只按一下 Shift、沒有同時按其他鍵時才算。",
            Options = () => ["切換中英", "不切換"],
            Describe = i => i == 0 ? "單按一下就在中文、英文之間切換。" : "單按 Shift 不做任何事；要切換請按工作列的「中／A」。",
            Read = () => draft.ShiftToggle ? 0 : 1,
            Write = index => draft.ShiftToggle = index == 0,
            Script = () => QuickSetupDemos.Shift(draft.ShiftToggle),
        };
        yield return new SetupQuestion
        {
            Key = "learning",
            Chapter = SetupChapter.Choosing,
            Quick = true,
            Topic = "記住我選的字",
            Title = () => "要記住你選的字嗎？",
            Lead = () => "記下來的只存在這台電腦。",
            Options = () => ["記住", "不記"],
            Describe = i => i == 0 ? "你改選過的字，下次遇到同樣的前文會優先出現。" : "每次都照內建的順序，不記你選過什麼。",
            Read = () => draft.Learning ? 0 : 1,
            Write = index => draft.Learning = index == 0,
            Script = () => QuickSetupDemos.Learning(draft.Learning),
        };
        yield return new SetupQuestion
        {
            Key = "panel",
            Chapter = SetupChapter.Choosing,
            Topic = "組字面板",
            Title = () => "要顯示組字面板嗎？",
            Lead = () => "組字面板會在選字清單的位置多顯示一條整句。",
            Options = () => ["關閉", "開啟"],
            Describe = i => i == 0 ? "字就打在 App 裡，畫面最乾淨。" : "游標移進句子時，會標出游標所在的字；游標在句尾時不標。",
            Read = () => draft.PanelShown ? 1 : 0,
            Write = index => draft.PanelChoice = index == 1,
            Enabled = () => !draft.PanelForced,
            Note = () => draft.PanelForced ? $"{SettingsViewModel.RawKeyMixingName}要靠它提示注音，所以固定開啟；換回其他混打方式就恢復你原本的選擇。" : null,
            Script = () => QuickSetupDemos.Panel(draft.PanelShown, draft.WindowsInteraction),
        };
    }
}
