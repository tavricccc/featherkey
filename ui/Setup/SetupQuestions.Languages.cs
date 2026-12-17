using Shanjie_UI.ViewModels;
namespace Shanjie_UI.Setup;

/// The chapter about English, switching and symbols. The words are checked against what each key does in
/// `windows/src/tsf/keys.rs` and the help in SettingsViewModel.
internal sealed partial class SetupQuestions
{
    IEnumerable<SetupQuestion> Languages()
    {
        if (draft.IsZhuyin) yield return MixZhuyin(); else if (draft.IsShuangpin) yield return MixShuangpin();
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
        if (draft.ShiftToggle) yield return new SetupQuestion
        {
            Key = "shift-side",
            Chapter = SetupChapter.Languages,
            Topic = "切換用的 Shift",
            Title = () => "用哪一邊的 Shift 切換？",
            Lead = () => "常不小心按到的話，可以只留一邊。",
            Options = () => ["左右都可以", "只用左邊", "只用右邊"],
            Describe = i => i switch { 0 => "單按哪一邊都會切換。", 1 => "單按右邊的 Shift 不會切換。", _ => "單按左邊的 Shift 不會切換。" },
            Read = () => draft.ShiftSide,
            Write = index => draft.ShiftSide = index,
            Script = () => QuickSetupDemos.ShiftSide(draft.ShiftSide),
        };
        yield return new SetupQuestion
        {
            Key = "spacing",
            Chapter = SetupChapter.Languages,
            Topic = "中英文間的空格",
            Title = () => "中英文之間要加空格嗎？",
            Lead = () => "中文和英文、數字相鄰的地方。",
            Options = () => ["自動加空格", "不加"],
            Describe = i => i == 0 ? "送出時幫你補上，例如「我在用 Notion 寫」。" : "照你打的送出，例如「我在用Notion寫」。",
            Read = () => draft.CjkSpacing ? 0 : 1,
            Write = index => draft.CjkSpacing = index == 0,
            Script = () => QuickSetupDemos.Spacing(draft.CjkSpacing, draft.IsZhuyin && draft.Mix != MixChoice.Off && (draft.SupportsAutomatic || draft.Mix == MixChoice.RawKeys)),
        };
        // The other keyboards have no symbol widths to choose.
        if (draft.IsZhuyin) yield return Punctuation();
        yield return Output();
    }
    SetupQuestion MixZhuyin()
    {
        // Off is only ever the person's own earlier choice; it stays until another option is picked.
        MixChoice[] mixes = draft.SupportsAutomatic ? [MixChoice.Automatic, MixChoice.RawKeys] : [MixChoice.Off, MixChoice.RawKeys];
        // Without the automatic judgement the stored upstream flag does nothing, so it reads as off.
        MixChoice Shown() => draft.Mix switch { MixChoice.Automatic when !draft.SupportsAutomatic => MixChoice.Off, var mix => mix };
        if (!mixes.Contains(Shown())) mixes = [.. mixes, Shown()];
        return new SetupQuestion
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
            Script = () => Shown() switch { MixChoice.RawKeys => QuickSetupDemos.MixRawKeys(), MixChoice.Automatic => QuickSetupDemos.MixAutomatic(), _ => QuickSetupDemos.Unchanged("維持你現在的混打設定") },
        };
    }
    /// Double Pinyin has the judgement only; it lists English words among the Chinese ones.
    SetupQuestion MixShuangpin() => new()
    {
        Key = "mix",
        Chapter = SetupChapter.Languages,
        Quick = true,
        Topic = "中英文混著打",
        Title = () => "雙拼要順便找英文嗎？",
        Lead = () => "打中文時夾幾個英文字，可以不必先切換。",
        Options = () => ["自動判斷", "不混打"],
        Describe = i => i == 0 ? "照打字母，英文和「CP值」這類詞會一起列出來。" : "只列中文，要打英文先切換。",
        Read = () => draft.Mix == MixChoice.Automatic ? 0 : 1,
        Write = index => draft.Mix = index == 0 ? MixChoice.Automatic : MixChoice.Off,
        Script = () => QuickSetupDemos.MixShuangpin(draft.Mix == MixChoice.Automatic),
    };
    SetupQuestion Punctuation()
    {
        bool own = draft.OwnMarks, windows = draft.WindowsInteraction;
        return new SetupQuestion
        {
            Key = "punctuation",
            Chapter = SetupChapter.Languages,
            Topic = "標點符號",
            Title = () => "標點要全形還是半形？",
            Lead = () => "打中文時按 Shift 加符號鍵，出來的標點。",
            Options = () => [own && windows ? "我選過的符號用全形" : "全形", own && !windows ? "我選過的符號用半形" : windows ? "半形" : "部分用半形"],
            Describe = i => (i == 0, windows) switch
            {
                (true, true) => own ? "照你勾選過的清單，其他符號維持半形。" : "！？：（） 和中文字一樣寬。",
                (false, true) => "! ? : ( ) 和英文一樣窄。",
                (true, false) => "！？：（） 和中文字一樣寬。",
                _ => own ? "照你勾選過的清單，其他標點維持全形。" : "! @ # 這類符號用半形，？：，。仍是全形。",
            },
            Note = () => "每個符號要全形或半形，設定裡可以逐一挑選。",
            Read = () => draft.MarksFull ? 0 : 1,
            Write = index => draft.MarksFull = index == 0,
            Script = () => QuickSetupDemos.Punctuation(draft.MarkIsFull(QuickSetupDraft.MarkExclamation), draft.MarkIsFull(QuickSetupDraft.MarkQuestion)),
        };
    }
    SetupQuestion Output()
    {
        OutputChoice[] outputs = draft.StartsZhuyinOnly ? [OutputChoice.Traditional, OutputChoice.Simplified, OutputChoice.Zhuyin] : [OutputChoice.Traditional, OutputChoice.Simplified];
        return new SetupQuestion
        {
            Key = "simplified",
            Chapter = SetupChapter.Languages,
            Topic = "輸出的文字",
            Title = () => "要輸出正體字還是簡體字？",
            Lead = () => "選字時看到的都是正體，差別在送出的字。",
            Options = () => outputs.Select(o => o switch { OutputChoice.Traditional => "正體字", OutputChoice.Simplified => "簡體字", _ => "維持只輸出注音" }).ToArray(),
            Describe = i => outputs[i] switch { OutputChoice.Traditional => "照選的字送出。", OutputChoice.Simplified => "送出時轉成簡體字。", _ => "打什麼注音就送出什麼注音，不轉成字。" },
            Read = () => Array.IndexOf(outputs, draft.Output),
            Write = index => draft.Output = outputs[index],
            Script = () => draft.Output == OutputChoice.Zhuyin ? QuickSetupDemos.Unchanged("維持你現在的輸出方式") : QuickSetupDemos.Output(draft.Output == OutputChoice.Simplified),
        };
    }
}
