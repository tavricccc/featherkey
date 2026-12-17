using System.Numerics;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
using Microsoft.UI.Xaml.Shapes;
using Shanjie_UI.Setup;
namespace Shanjie_UI.Controls;

/// <summary>The things to try, each with a ring that a check covers with a small spring once it worked.</summary>
internal sealed partial class PracticeList : UserControl
{
    readonly IReadOnlyList<PracticeTask> tasks;
    readonly Border[] checks;
    readonly UIElement[] rows;
    readonly bool[] done;
    internal PracticeList(IReadOnlyList<PracticeTask> tasks)
    {
        IsTabStop = false;
        this.tasks = tasks; checks = new Border[tasks.Count]; rows = new UIElement[tasks.Count]; done = new bool[tasks.Count];
        var column = new StackPanel { Spacing = 12 };
        for (int i = 0; i < tasks.Count; i++) column.Children.Add(rows[i] = Row(i));
        Content = column;
    }
    Grid Row(int index)
    {
        var task = tasks[index];
        var check = checks[index] = new Border { Width = 20, Height = 20, CornerRadius = new CornerRadius(10), Background = Motion.Accent, Opacity = 0, Child = new Icon { Glyph = "check", Width = 12, Height = 12, Foreground = Motion.OnAccent } };
        var mark = new Grid { Width = 20, Height = 20, VerticalAlignment = VerticalAlignment.Top };
        mark.Children.Add(new Ellipse { Stroke = Motion.Resource("SjText3Brush"), StrokeThickness = 1.5 }); mark.Children.Add(check);
        var text = new StackPanel { Spacing = 1 };
        text.Children.Add(new TextBlock { Text = task.Title, FontSize = 14, FontWeight = FontWeights.SemiBold, Foreground = Motion.Resource("SjText1Brush") });
        text.Children.Add(new TextBlock { Text = task.How, FontSize = 12.5, LineHeight = 19, TextWrapping = TextWrapping.Wrap, Foreground = Motion.Resource("SjText2Brush") });
        var row = new Grid { ColumnSpacing = 12 };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto }); row.ColumnDefinitions.Add(new ColumnDefinition());
        row.Children.Add(mark); Grid.SetColumn(text, 1); row.Children.Add(text);
        return row;
    }
    /// A task stays done once it worked, whatever happens to the text afterwards.
    internal void Typed(string text)
    {
        for (int i = 0; i < tasks.Count; i++) if (tasks[i].Typed?.Invoke(text) == true) Complete(i);
    }
    internal void WordAdded() { for (int i = 0; i < tasks.Count; i++) if (tasks[i].Typed is null) Complete(i); }
    void Complete(int index)
    {
        if (done[index]) return;
        done[index] = true;
        var check = checks[index]; check.Opacity = 1;
        AutomationProperties.SetItemStatus(rows[index], "完成");
        if (!Motion.Animated) return;
        var v = ElementCompositionPreview.GetElementVisual(check); var c = v.Compositor;
        v.CenterPoint = new Vector3((float)check.Width / 2, (float)check.Height / 2, 0);
        var grow = c.CreateVector3KeyFrameAnimation();
        grow.InsertKeyFrame(0, new Vector3(0.4f, 0.4f, 1)); grow.InsertKeyFrame(1, Vector3.One, Motion.Ease(c, Motion.Spring)); grow.Duration = Motion.Duration(Motion.Slow);
        v.StartAnimation("Scale", grow);
    }
    internal IReadOnlyList<string> DoneForVerification => [.. tasks.Where((_, i) => done[i]).Select(t => t.Key)];
}
