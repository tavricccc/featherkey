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
        string lead = reopened ? "從已儲存的設定開始，一步一步重新挑選。按「取消」不會改動任何東西。"
            : "先認識它能做什麼，再照你的習慣挑選。\n每一題都能當場試打。";
        var heading = Line(title, 32, "SjText1Brush", FontWeights.SemiBold); heading.TextAlignment = TextAlignment.Center;
        var body = Line(lead, 15, "SjText2Brush", null, 24); body.TextAlignment = TextAlignment.Center; body.MaxWidth = 460; body.HorizontalAlignment = HorizontalAlignment.Center;
        var paths = new ChoiceCards(CardStyle, [("完整介紹與設定", "先看介紹，再逐項挑選；任何一章都能跳過。"), ("只設定最常用的幾項", $"直接回答 {questions.All().Count(q => q.Quick)} 個問題。")], full ? 0 : 1, "要怎麼開始") { Width = 420, Margin = new Thickness(0, 14, 0, 0) };
        paths.Chosen += index => { full = index == 0; BuildSteps(); };
        var hint = Line("Enter 繼續　Esc 上一步　方向鍵選擇", 12, "SjText3Brush"); hint.TextAlignment = TextAlignment.Center; hint.Margin = new Thickness(0, 8, 0, 0);
        var column = new StackPanel { Spacing = 8, VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(40, 0, 40, 16) };
        foreach (var part in new UIElement[] { hero, heading, body, paths, hint }) column.Children.Add(part);
        return new Page { Root = new Grid { Children = { column } }, Parts = [hero, heading, body, paths, hint], Title = title, Hero = logo, Cards = paths, Focus = paths.Focusable };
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
    Page Finish()
    {
        var mark = new FinishMark { HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 34, 0, 10) };
        string title = applied || !draft.HadSettings ? "都好了，試打看看" : "沒有改動，試打看看";
        string lead = applied ? "設定已經存好，輕羽輸入法馬上套用。" : draft.HadSettings ? "你的設定維持原樣。" : "你選的就是預設值，輕羽輸入法已經照這樣運作。";
        var heading = Line(title, 28, "SjText1Brush", FontWeights.SemiBold); heading.TextAlignment = TextAlignment.Center;
        var body = Line(lead, 14, "SjText2Brush"); body.TextAlignment = TextAlignment.Center;
        var tryBox = new TextBox { AcceptsReturn = true, TextWrapping = TextWrapping.Wrap, MinHeight = 68, FontSize = 15, PlaceholderText = "在這裡打打看，例如「今天天氣很好」" };
        AutomationProperties.SetName(tryBox, "試打區，這裡的字不會被儲存");
        var tip = new TextBlock { Text = "這裡打的字不會被儲存。沒看到注音的話，按 Win＋空白鍵切換到輕羽輸入法。", Style = (Style)Application.Current.Resources["SjNote"] };
        // Two pairs a line, so the whole finish fits the window.
        var summary = new Grid { ColumnSpacing = 14, RowSpacing = 5 };
        foreach (var width in new[] { GridLength.Auto, new GridLength(1, GridUnitType.Star), GridLength.Auto, new GridLength(1, GridUnitType.Star) }) summary.ColumnDefinitions.Add(new ColumnDefinition { Width = width });
        int entries = 0;
        void Row(string name, string value)
        {
            int row = entries / 2, column = entries % 2 * 2; entries++;
            if (summary.RowDefinitions.Count <= row) summary.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            var label = Line(name, 12, "SjText3Brush"); var shown = Line(value, 12, "SjText1Brush");
            Grid.SetRow(label, row); Grid.SetRow(shown, row); Grid.SetColumn(label, column); Grid.SetColumn(shown, column + 1);
            summary.Children.Add(label); summary.Children.Add(shown);
        }
        foreach (var q in asked) Row(q.Topic, q.Key == "template" ? questions.TemplateName : q.Shown);
        var card = new Border { Background = Motion.Resource("SjFillControlBrush"), BorderBrush = Motion.Resource("SjStrokeBrush"), BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(14), Padding = new Thickness(16, 12, 16, 12) };
        var inside = new StackPanel { Spacing = 8 }; inside.Children.Add(Line("你的選擇", 12, "SjText2Brush", FontWeights.SemiBold)); inside.Children.Add(summary);
        card.Child = inside;
        var later = new TextBlock { Text = "之後想改，到設定的「一般」按「重新開啟初始設定」，或在各分頁逐項調整。", Style = (Style)Application.Current.Resources["SjNote"] };
        var column = new StackPanel { Spacing = 10, MaxWidth = 520, Padding = new Thickness(0, 0, 0, 12), HorizontalAlignment = HorizontalAlignment.Center };
        var parts = new UIElement[] { heading, body, tryBox, tip, card, later };
        column.Children.Add(mark); foreach (var part in parts) column.Children.Add(part);
        var scroll = Scrolling(column); scroll.Padding = new Thickness(40, 0, 40, 0);
        return new Page { Root = scroll, Parts = [.. parts], Title = title, Mark = mark, Focus = tryBox, Scroll = scroll };
    }
}
