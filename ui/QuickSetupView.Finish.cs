using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Shanjie_UI.Controls;
using Shanjie_UI.Setup;
namespace Shanjie_UI;

/// <summary>The last screen: things to try with the answers just saved, and every answer with the way back to it.</summary>
public sealed partial class QuickSetupView
{
    PracticeList? practice;
    TextBox? practiceBox;

    Page Finish()
    {
        const string title = "都好了，試打看看";
        var mark = new FinishMark { HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 40, 0, 4) };
        var heading = Line(title, 28, "SjText1Brush", FontWeights.SemiBold); heading.TextAlignment = TextAlignment.Center;
        string saved = applied ? "設定已經存好，輕羽輸入法馬上套用。" : draft.HadSettings ? "你的設定維持原樣。" : "你選的就是預設值，輕羽輸入法已經照這樣運作。";
        var body = Line(saved, 14, "SjText2Brush"); body.TextAlignment = TextAlignment.Center;
        var tasks = practice = new PracticeList(SetupPractice.Tasks(draft)) { Margin = new Thickness(2, 10, 0, 0) };
        var box = practiceBox = PracticeBox(tasks);
        var tip = new TextBlock { Text = "這裡打的字不會被儲存。沒看到注音的話，按 Win＋空白鍵切換到輕羽輸入法。", Style = (Style)Application.Current.Resources["SjNote"] };
        var column = new StackPanel { Spacing = 8, Padding = new Thickness(0, 0, 6, 12) };
        column.Children.Add(mark);
        foreach (var part in new UIElement[] { heading, body, box, tip, tasks }) column.Children.Add(part);
        var answers = Answers();
        // The answers can outgrow the window, so they scroll on their own and the try box stays in view.
        var left = Scrolling(column); var right = Scrolling(answers);
        var root = new Grid { ColumnSpacing = 36, Padding = new Thickness(44, 0, 36, 0) };
        root.ColumnDefinitions.Add(new ColumnDefinition()); root.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(348) });
        root.Children.Add(left); Grid.SetColumn(right, 1); root.Children.Add(right);
        AddedWordWatch? watch = null;
        root.Loaded += (_, _) => watch ??= new AddedWordWatch(DispatcherQueue, tasks.WordAdded);
        root.Unloaded += (_, _) => { watch?.Dispose(); watch = null; };
        return new Page { Root = root, Parts = [heading, body, box, tip, tasks, answers], Title = title, Mark = mark, Focus = box };
    }

    /// Only finished text counts: raw-key mixing shows letters while a syllable is still being typed.
    static TextBox PracticeBox(PracticeList tasks)
    {
        var box = new TextBox { FontSize = 15, MinHeight = 44, Margin = new Thickness(0, 10, 0, 0), Padding = new Thickness(12, 11, 12, 9), AcceptsReturn = true, TextWrapping = TextWrapping.Wrap, PlaceholderText = "在這裡打打看" };
        AutomationProperties.SetName(box, "試打區，這裡的字不會被儲存");
        bool composing = false;
        box.TextCompositionStarted += (_, _) => composing = true;
        box.TextCompositionEnded += (_, _) => { composing = false; tasks.Typed(box.Text); };
        box.TextChanged += (_, _) => { if (!composing) tasks.Typed(box.Text); };
        return box;
    }

    StackPanel Answers()
    {
        var list = new StackPanel { Spacing = 2 };
        SetupChapter? chapter = null;
        foreach (var q in asked)
        {
            if (q.Chapter != chapter)
            {
                var name = Line(SetupQuestions.ChapterName(q.Chapter), 12, "SjText3Brush", FontWeights.SemiBold);
                name.Margin = new Thickness(10, chapter is null ? 2 : 12, 10, 2);
                list.Children.Add(name); chapter = q.Chapter;
            }
            list.Children.Add(AnswerRow(q));
        }
        var card = new Border { Background = Motion.Resource("SjFillControlBrush"), BorderBrush = Motion.Resource("SjStrokeBrush"), BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(14), Padding = new Thickness(8, 10, 8, 10), Child = list };
        var heading = Line("你的選擇", 15, "SjText1Brush", FontWeights.SemiBold);
        var note = new TextBlock { Text = "點一項就能回去改。之後也可以到設定的「一般」重新開啟初始設定。", Style = (Style)Application.Current.Resources["SjNote"] };
        var column = new StackPanel { Spacing = 8, Padding = new Thickness(0, 30, 4, 12) };
        foreach (var part in new UIElement[] { heading, card, note }) column.Children.Add(part);
        return column;
    }
    Button AnswerRow(SetupQuestion q)
    {
        string shown = q.Key == "template" ? questions.TemplateName : q.Shown;
        var name = Line(q.Topic, 13, "SjText2Brush"); var value = Line(shown, 13, "SjText1Brush");
        value.TextAlignment = TextAlignment.Right; value.TextWrapping = TextWrapping.NoWrap; value.TextTrimming = TextTrimming.CharacterEllipsis;
        // The quiet button centers its content, so the row carries the width itself.
        var line = new Grid { Width = 304, ColumnSpacing = 12 };
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto }); line.ColumnDefinitions.Add(new ColumnDefinition());
        line.Children.Add(name); Grid.SetColumn(value, 1); line.Children.Add(value);
        var row = new Button { Style = (Style)Root.Resources["QuietButton"], Content = line, HorizontalAlignment = HorizontalAlignment.Stretch, MinHeight = 32, Padding = new Thickness(10, 5, 10, 5) };
        AutomationProperties.SetName(row, $"{q.Topic}：{shown}，按下回去改");
        row.Click += (_, _) => Go(steps.FindIndex(s => s.Key == q.Key));
        return row;
    }

    internal IReadOnlyList<string> PracticeDoneForVerification => practice!.DoneForVerification;
    internal void PracticeForVerification(string text) => practiceBox!.Text = text;
    internal IReadOnlyList<Button> AnswersForVerification() => [.. Descendants(page!.Root).OfType<Button>().Where(b => AutomationProperties.GetName(b).EndsWith("，按下回去改", StringComparison.Ordinal))];
    static IEnumerable<DependencyObject> Descendants(DependencyObject parent)
    {
        for (int i = 0; i < Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            var child = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChild(parent, i);
            yield return child;
            foreach (var inner in Descendants(child)) yield return inner;
        }
    }
}
