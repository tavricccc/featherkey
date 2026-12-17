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
    internal IEnumerable<SetupQuestion> All() => [Template(), .. Languages(), .. Choosing(), .. Appearance()];
    internal string TemplateName => draft.Template switch { QuickTemplate.Shanjie => "空白選字風格", QuickTemplate.Windows => "微軟注音風格", _ => "你現在的設定" };
    internal static string ChapterName(SetupChapter chapter) => chapter switch
    {
        SetupChapter.Meet => "認識輕羽",
        SetupChapter.Keyboard => "打字方式",
        SetupChapter.Languages => "中英文與符號",
        SetupChapter.Choosing => "選字",
        SetupChapter.Appearance => "外觀",
        _ => "完成",
    };
    internal KeyFace ZhuyinFace => KeyFace.Standard;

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
                ? "選範本會換成一份新的設定：語言模型、詞包、個人詞典檔和聊天 App 清單會留著，外觀、字級、模糊音等其他調整回到範本的預設。原本的設定檔會先備份。"
                : "你的詞庫和學到的字都不會受影響。",
            Script = () => draft.Template == QuickTemplate.Keep ? QuickSetupDemos.Keep() : QuickSetupDemos.Template(draft.Template == QuickTemplate.Windows),
        };
    }
}
