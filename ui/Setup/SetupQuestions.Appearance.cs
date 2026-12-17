namespace Shanjie_UI.Setup;

/// The chapter about the look. The window itself follows the answers too; nothing is saved before the finish.
internal sealed partial class SetupQuestions
{
    /// Ready colours, told apart at a glance and dark enough to select with white text.
    static readonly (string Name, string Color)[] Accents = [("松綠", "#2E7D5B"), ("陶橘", "#B8562B"), ("莓紅", "#B83C62"), ("葡萄紫", "#7653B8")];
    static readonly (int Value, string Name)[] FontSizes = [(14, "小"), (16, "標準"), (20, "大"), (26, "特大")];
    static readonly (int Value, string Name, string Description)[] Tints = [
        (0, "最透", "背後的畫面透出來最多。"), (42, "標準", "隱約看得到背後，字也清楚。"), (100, "不透明", "完全看不到背後。")];

    IEnumerable<SetupQuestion> Appearance()
    {
        yield return new SetupQuestion
        {
            Key = "theme",
            Chapter = SetupChapter.Appearance,
            Topic = "主題",
            Title = () => "喜歡淺色還是深色？",
            Lead = () => "選字框和輕羽自己的視窗都照這個。",
            Options = () => ["跟隨 Windows", "淺色", "深色"],
            Describe = i => i switch { 0 => "Windows 換成深色時跟著換。", 1 => "一直用淺色。", _ => "一直用深色。" },
            Read = () => draft.Theme,
            Write = index => draft.Theme = index,
            Preview = SetupPreview.Candidates,
        };
        yield return Accent();
        yield return Steps("font-size", "候選字大小", "候選字要多大？", "右邊就是實際的大小。", FontSizes.Select(s => (s.Value, s.Name, $"{s.Value} 級字。")).ToArray(),
            draft.StartingFontSize, value => $"你設定的 {value} 級字。", () => draft.FontSize, value => draft.FontSize = value, SetupPreview.Candidates);
        yield return Steps("glass", "視窗透明度", "視窗要多透明？", "輕羽自己的視窗，像這個視窗和設定。選字框固定不透明，字才清楚。", Tints,
            draft.StartingGlassTint, value => $"你設定的濃度 {value}。", () => draft.GlassTint, value => draft.GlassTint = value, SetupPreview.Window);
    }
    SetupQuestion Accent()
    {
        List<(string Name, string Description, (string Mode, string Color) Value)> colors = [
            ("預設藍", "", ("default", "")), ("跟隨 Windows", "Windows 設定的強調色。", ("windows", "")), .. Accents.Select(a => (a.Name, "", ("custom", a.Color)))];
        if (!colors.Any(c => c.Value == draft.StartingAccent)) colors.Add(("維持現在的顏色", draft.StartingAccent.Color, draft.StartingAccent));
        return new SetupQuestion
        {
            Key = "accent",
            Chapter = SetupChapter.Appearance,
            Topic = "強調色",
            Title = () => "挑一個顏色",
            Lead = () => "選中的候選字和按鈕會用這個顏色。",
            Options = () => colors.Select(c => c.Name).ToArray(),
            Describe = i => colors[i].Description,
            Swatches = () => [.. colors.Select(c => AppearanceController.AccentOf(c.Value.Mode, c.Value.Color))],
            Read = () => colors.FindIndex(c => c.Value == draft.Accent),
            Write = index => draft.Accent = colors[index].Value,
            Preview = SetupPreview.Candidates,
        };
    }
    /// A number offered in a few steps; one the person already set between them stays on offer.
    static SetupQuestion Steps(string key, string topic, string title, string lead, (int Value, string Name, string Description)[] steps, int starting, Func<int, string> own, Func<int> read, Action<int> write, SetupPreview preview)
    {
        if (!steps.Any(s => s.Value == starting)) steps = [.. steps, (starting, "維持現在的", own(starting))];
        return new SetupQuestion
        {
            Key = key,
            Chapter = SetupChapter.Appearance,
            Topic = topic,
            Title = () => title,
            Lead = () => lead,
            Options = () => steps.Select(s => s.Name).ToArray(),
            Describe = i => steps[i].Description,
            Read = () => Array.FindIndex(steps, s => s.Value == read()),
            Write = index => write(steps[index].Value),
            Preview = preview,
        };
    }
}
