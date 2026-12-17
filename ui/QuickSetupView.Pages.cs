using System.Numerics;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Shanjie_UI.Controls;
using Shanjie_UI.Setup;
using Shanjie_UI.ViewModels;
using Windows.System;
namespace Shanjie_UI;

/// <summary>The screens of the initial setup, built in code: the welcome, the introduction, the questions and the finish.</summary>
public sealed partial class QuickSetupView
{
    Style CardStyle => (Style)Root.Resources["QuickChoice"];

    /// <summary>One screen: its root, the parts that arrive one after another, and its demo if it has one.</summary>
    sealed class Page
    {
        internal required FrameworkElement Root;
        internal required List<UIElement> Parts;
        internal required string Title;
        internal TypingDemo? Demo;
        internal AppearancePreview? Preview;
        internal ChoiceCards? Cards;
        internal Control? Focus;
        internal FinishMark? Mark;
        internal ScrollViewer? Scroll;
        internal FrameworkElement? Hero;
    }

    static TextBlock Line(string text, double size, string brush, Windows.UI.Text.FontWeight? weight = null, double? height = null) => new()
    {
        Text = text,
        FontSize = size,
        TextWrapping = TextWrapping.Wrap,
        Foreground = Motion.Resource(brush),
        FontWeight = weight ?? FontWeights.Normal,
        LineHeight = height ?? 0,
        IsTextSelectionEnabled = false,
    };
    static ScrollViewer Scrolling(UIElement content) => new() { Content = content, HorizontalScrollMode = ScrollMode.Disabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };

    Page Welcome()
    {
        var hero = new Grid { Width = 168, Height = 112, HorizontalAlignment = HorizontalAlignment.Center };
        if (!Motion.HighContrast) hero.Children.Add(new Microsoft.UI.Xaml.Shapes.Ellipse { Width = 168, Height = 112, Fill = Glow() });
        var logo = new Image { Source = new BitmapImage(new Uri("ms-appx:///Assets/Square150x150Logo.scale-200.png")), Width = 72, Height = 72, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetAccessibilityView(logo, AccessibilityView.Raw);
        hero.Children.Add(logo);
        string title = reopened ? "初始設定" : "歡迎使用輕羽輸入法";
        string lead = reopened ? "直接套用預設設定，或按「自訂」從已儲存的設定一步一步挑選。按「取消」不會改動任何東西。"
            : "按下「使用預設設定」就能立刻開始打字；想依習慣逐項挑選，可以按「自訂」。";
        var heading = Line(title, 32, "SjText1Brush", FontWeights.SemiBold); heading.TextAlignment = TextAlignment.Center;
        var body = Line(lead, 15, "SjText2Brush", null, 24); body.TextAlignment = TextAlignment.Center; body.MaxWidth = 460; body.HorizontalAlignment = HorizontalAlignment.Center;
        var summaryList = new StackPanel { Spacing = 10 };
        foreach (var (topic, detail) in new (string, string)[] {
            ("鍵盤與打字", "標準注音、微軟注音按鍵習慣"),
            ("中英文混打", SettingsViewModel.RawKeyMixingName + "（直接打英文字母，按聲調變中文）"),
            ("詞庫與選字", "常用詞包已開啟，選字與學習皆留在本機"),
        })
        {
            var row = new Grid { ColumnSpacing = 16 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(84) });
            row.ColumnDefinitions.Add(new ColumnDefinition());
            row.Children.Add(Line(topic, 13, "SjText2Brush", FontWeights.SemiBold));
            var value = Line(detail, 13, "SjText1Brush"); Grid.SetColumn(value, 1); row.Children.Add(value);
            summaryList.Children.Add(row);
        }
        var summary = new Border
        {
            Width = 440,
            Margin = new Thickness(0, 14, 0, 0),
            Padding = new Thickness(18, 14, 18, 14),
            CornerRadius = new CornerRadius(14),
            BorderThickness = new Thickness(1),
            Background = Motion.Resource("SjFillControlBrush"),
            BorderBrush = Motion.Resource("SjStrokeBrush"),
            Child = summaryList,
        };
        var hint = Line("Enter 使用預設設定　之後隨時可在設定中調整", 12, "SjText3Brush"); hint.TextAlignment = TextAlignment.Center; hint.Margin = new Thickness(0, 8, 0, 0);
        var column = new StackPanel { Spacing = 8, VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(40, 0, 40, 16) };
        foreach (var part in new UIElement[] { hero, heading, body, summary, hint }) column.Children.Add(part);
        return new Page { Root = new Grid { Children = { column } }, Parts = [hero, heading, body, summary, hint], Title = title, Hero = logo };
    }
    /// The introduction: one thing it does per screen, with a large scene of it.
    Page Intro(string title, string lead, UIElement scene)
    {
        var heading = Line(title, 30, "SjText1Brush", FontWeights.SemiBold, 40); heading.TextAlignment = TextAlignment.Center;
        var body = Line(lead, 15, "SjText2Brush", null, 24); body.TextAlignment = TextAlignment.Center; body.MaxWidth = 520; body.HorizontalAlignment = HorizontalAlignment.Center;
        var holder = new Grid { Width = 560, Margin = new Thickness(0, 20, 0, 0), Children = { scene } };
        var column = new StackPanel { Spacing = 6, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(40, 4, 40, 12) };
        foreach (var part in new UIElement[] { heading, body, holder }) column.Children.Add(part);
        return new Page { Root = new Grid { Children = { column } }, Parts = [heading, body, holder], Title = title, Demo = scene as TypingDemo };
    }
    static TypingDemo Scene(DemoScript script, double height)
    {
        var demo = new TypingDemo(1.6) { Height = script.Keys is null ? height : height + 60 };
        demo.Play(script);
        return demo;
    }
    IEnumerable<Step> Introduction()
    {
        Step Meet(string key, Func<Page> build) => new(key, SetupChapter.Meet, build);
        yield return Meet("sentence", () => Intro("一句話打完，字自己選對", "整句一起看，前面猜錯的字會跟著後文改過來。", Scene(QuickSetupDemos.WholeSentence(questions.ZhuyinFace), 210)));
        yield return Meet("mixing", () => Intro("中文打到一半，直接打英文", "不必先切換；常見的英文名稱還會寫成正確的大小寫。", Scene(QuickSetupDemos.Mixing(questions.ZhuyinFace), 210)));
        yield return Meet("learn", () => Intro("越用越懂你", "改選過的字它會記得，下次先拿出來。", Scene(QuickSetupDemos.Learning(true), 290)));
        yield return Meet("local", () => Intro("你打的字只留在這台電腦", "選字、學習和詞庫都在本機。只有檢查更新和下載模型時會連上網路。", new LocalScene()));
    }

    /// A soft accent light behind the logo.
    static Brush Glow()
    {
        var accent = Motion.AccentColor;
        var brush = new RadialGradientBrush();
        brush.GradientStops.Add(new GradientStop { Offset = 0, Color = Motion.WithAlpha(accent, 0.30) });
        brush.GradientStops.Add(new GradientStop { Offset = 0.6, Color = Motion.WithAlpha(accent, 0.08) });
        brush.GradientStops.Add(new GradientStop { Offset = 1, Color = Motion.WithAlpha(accent, 0) });
        return brush;
    }

    /// A question: title and short copy with the answers on the left, the demo of the chosen answer on the right.
    Page Ask(SetupQuestion q)
    {
        var title = Line(q.Title(), 28, "SjText1Brush", FontWeights.SemiBold, 38);
        var lead = Line(q.Lead(), 14, "SjText2Brush", null, 22);
        var cards = new ChoiceCards(CardStyle, q.Options().Select((o, i) => (o, q.Describe(i))).ToList(), Math.Max(0, q.Read()), q.Title(), q.Swatches?.Invoke()) { Margin = new Thickness(0, 14, 0, 0) };
        cards.SetEnabled(q.Enabled());
        var note = Line(q.Note() ?? "", 12, "SjText3Brush", null, 18);
        note.Visibility = q.Note() is null ? Visibility.Collapsed : Visibility.Visible;
        var left = new StackPanel { Spacing = 6, Padding = new Thickness(0, 0, 6, 8) };
        foreach (var part in new UIElement[] { title, lead, cards, note }) left.Children.Add(part);
        var script = q.Script?.Invoke();
        var demo = script is null ? null : new TypingDemo { Height = script.Keys is null ? 260 : 336 };
        if (script is not null) demo!.Play(script);
        var preview = script is null ? new AppearancePreview(q.Preview == SetupPreview.Window, draft.Current) : null;
        var aside = new StackPanel { Spacing = 8, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 8, 0, 0) };
        aside.Children.Add((UIElement?)demo ?? preview!);
        aside.Children.Add(TryBox());
        aside.Children.Add(new TextBlock { Text = "試打用的是左邊選的設定。沒看到注音的話，按 Win＋空白鍵切換到輕羽輸入法。", Style = (Style)Application.Current.Resources["SjNote"], Margin = new Thickness(2, 0, 2, 0) });
        var grid = new Grid { ColumnSpacing = 40, Padding = new Thickness(44, 26, 36, 4) };
        grid.ColumnDefinitions.Add(new ColumnDefinition()); grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(360) });
        grid.Children.Add(left); Grid.SetColumn(aside, 1); grid.Children.Add(aside);
        // The whole step scrolls, so parts sliding in are clipped only at the window's edge, not at a column's.
        var scroll = Scrolling(grid);
        var page = new Page { Root = scroll, Parts = [title, lead, cards, note, aside], Title = q.Title(), Demo = demo, Preview = preview, Cards = cards, Focus = cards.Focusable, Scroll = scroll };
        cards.Chosen += index =>
        {
            Answer(q, index, fromCards: true);
            note.Text = q.Note() ?? ""; note.Visibility = q.Note() is null ? Visibility.Collapsed : Visibility.Visible;
        };
        return page;
    }
    /// Writes an answer and shows what it does. From the harness it also moves the cards when that question is on screen.
    void Answer(SetupQuestion q, int index, bool fromCards = false)
    {
        if (index < 0 || index >= q.Options().Length || index == q.Read() || !q.Enabled()) return;
        q.Write(index);
        BuildSteps(); Progress();
        // The window takes on the look first; the cards and the preview below are drawn with it.
        Previewing?.Invoke(draft.Current);
        if (page?.Title != q.Title() || page.Cards is null) return;
        if (!fromCards) page.Cards.Choose(index);
        page.Cards.Colors();
        if (q.Script is { } script) page.Demo?.Play(script());
        page.Preview?.Show(draft.Current);
    }

    /// Types with the real input method: focusing it puts the answers so far in charge (<see cref="SetupTrial"/>).
    TextBox TryBox()
    {
        var box = new TextBox { FontSize = 15, MinHeight = 42, Padding = new Thickness(12, 10, 12, 9), PlaceholderText = "在這裡試打" };
        AutomationProperties.SetName(box, "試打區，這裡的字不會被儲存");
        box.GotFocus += (_, _) => Guard(draft.Try);
        return box;
    }
}
