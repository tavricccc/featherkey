using System.Numerics;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
namespace Shanjie_UI.Controls;

/// <summary>
/// The initial setup's chapters in the title bar: each name over a thin bar that fills as its screens go by. A name is
/// also the way there, so a chapter can be skipped or come back to.
/// </summary>
public sealed partial class ChapterRail : UserControl
{
    const double BarWidth = 72, BarHeight = 3;
    readonly StackPanel row = new() { Orientation = Orientation.Horizontal, Spacing = 2 };
    readonly List<(TextBlock Text, Border Track, Border Fill)> items = [];
    float[] shown = [];
    internal event Action<int>? Chosen;

    public ChapterRail() { IsTabStop = false; Content = row; }

    internal void SetChapters(IReadOnlyList<string> names, Style style)
    {
        if (items.Count == names.Count && items.Select(i => i.Text.Text).SequenceEqual(names)) return;
        row.Children.Clear(); items.Clear(); shown = new float[names.Count];
        for (int i = 0; i < names.Count; i++)
        {
            var text = new TextBlock { Text = names[i], FontSize = 12, HorizontalAlignment = HorizontalAlignment.Center };
            var radius = new CornerRadius(BarHeight / 2);
            var fill = new Border { Width = BarWidth, Height = BarHeight, CornerRadius = radius, Background = Motion.Accent };
            ElementCompositionPreview.GetElementVisual(fill).Scale = new Vector3(0, 1, 1);
            var bar = new Grid { Width = BarWidth, Height = BarHeight, CornerRadius = radius };
            var track = new Border { Opacity = 0.35 };
            bar.Children.Add(track); bar.Children.Add(fill);
            var column = new StackPanel { Spacing = 5 };
            column.Children.Add(text); column.Children.Add(bar);
            var button = new Button { Style = style, Content = column, Padding = new Thickness(6, 7, 6, 8), MinWidth = 0, MinHeight = 0 };
            AutomationProperties.SetName(button, names[i]);
            int index = i;
            button.Click += (_, _) => Chosen?.Invoke(index);
            items.Add((text, track, fill)); row.Children.Add(button);
        }
    }
    /// <param name="fraction">How much of the current chapter is behind, the screen on show included.</param>
    internal void Set(int current, double fraction, Choreography? timeline)
    {
        for (int i = 0; i < items.Count; i++)
        {
            var (text, track, fill) = items[i];
            track.Background = Motion.Resource("SjText3Brush");
            text.FontWeight = i == current ? FontWeights.SemiBold : FontWeights.Normal;
            text.Foreground = Motion.Resource(i == current ? "SjText1Brush" : "SjText2Brush");
            AutomationProperties.SetItemStatus(row.Children[i], i == current ? "目前的章節" : "");
            float to = i < current ? 1 : i > current ? 0 : (float)Math.Clamp(fraction, 0, 1);
            var visual = ElementCompositionPreview.GetElementVisual(fill);
            if (timeline is null || to == shown[i]) { visual.StopAnimation("Scale"); visual.Scale = new Vector3(to, 1, 1); }
            else timeline.Vector3(visual, "Scale", new Vector3(shown[i], 1, 1), new Vector3(to, 1, 1), 40, 480, Motion.Smooth, fill);
            shown[i] = to;
        }
    }
    internal int CountForVerification => items.Count;
}
