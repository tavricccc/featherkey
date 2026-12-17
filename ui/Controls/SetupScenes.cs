using System.Numerics;
using Microsoft.UI.Composition;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
using Microsoft.UI.Xaml.Media;
namespace Shanjie_UI.Controls;

/// <summary>What typing leaves behind drops into this computer and stays; the network beside it only carries updates and models.</summary>
internal sealed partial class LocalScene : UserControl
{
    readonly List<Border> kept = [];
    internal LocalScene()
    {
        IsTabStop = false;
        var chips = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, HorizontalAlignment = HorizontalAlignment.Center };
        foreach (string text in new[] { "你打的字", "學到的選字", "個人詞庫" }) { var chip = SetupScene.Chip(text, true); kept.Add(chip); chips.Children.Add(chip); }
        var computer = Place("shield", "這台電腦", chips);
        var traffic = new StackPanel { Spacing = 8, HorizontalAlignment = HorizontalAlignment.Center };
        traffic.Children.Add(SetupScene.Chip("檢查更新", false)); traffic.Children.Add(SetupScene.Chip("下載模型", false));
        var network = Place("globe", "網路", traffic);
        var grid = new Grid { Height = 220, ColumnSpacing = 14 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(2.4, GridUnitType.Star) }); grid.ColumnDefinitions.Add(new ColumnDefinition());
        grid.Children.Add(computer); Grid.SetColumn(network, 1); grid.Children.Add(network);
        Content = grid;
        Loaded += (_, _) => { for (int i = 0; i < kept.Count; i++) Fall(kept[i], i); };
    }
    static Border Place(string glyph, string name, UIElement content)
    {
        var column = new StackPanel { Spacing = 14, VerticalAlignment = VerticalAlignment.Center };
        column.Children.Add(new Icon { Glyph = glyph, Width = 30, Height = 30, Foreground = Motion.Resource("SjText2Brush"), HorizontalAlignment = HorizontalAlignment.Center });
        column.Children.Add(new TextBlock { Text = name, FontSize = 14, FontWeight = FontWeights.SemiBold, HorizontalAlignment = HorizontalAlignment.Center, Foreground = Motion.Resource("SjText1Brush") });
        column.Children.Add(content);
        return SetupScene.Card(column, new Thickness(16));
    }
    /// Falls in, one after another, and starts over; still with animations off.
    static void Fall(UIElement chip, int order)
    {
        if (!Motion.Animated) return;
        const float Total = 5200;
        var v = Choreography.Of(chip); var c = v.Compositor;
        float begin = order * 420 / Total, end = begin + 560 / Total;
        var fall = c.CreateVector3KeyFrameAnimation(); var fade = c.CreateScalarKeyFrameAnimation();
        fall.InsertKeyFrame(0, new Vector3(0, -54, 0)); fade.InsertKeyFrame(0, 0);
        if (begin > 0) { fall.InsertKeyFrame(begin, new Vector3(0, -54, 0)); fade.InsertKeyFrame(begin, 0); }
        fall.InsertKeyFrame(end, Vector3.Zero, Motion.Ease(c, Motion.Spring)); fade.InsertKeyFrame(end, 1, Motion.Ease(c, Motion.Smooth));
        fade.InsertKeyFrame(0.95f, 1); fade.InsertKeyFrame(1, 0);
        fall.InsertKeyFrame(1, Vector3.Zero);
        fall.Duration = fade.Duration = TimeSpan.FromMilliseconds(Total);
        fall.IterationBehavior = fade.IterationBehavior = AnimationIterationBehavior.Forever;
        v.StartAnimation("Translation", fall); v.StartAnimation("Opacity", fade);
    }
}

static class SetupScene
{
    internal static Border Card(UIElement content, Thickness padding) => new()
    {
        Child = content,
        Padding = padding,
        CornerRadius = new CornerRadius(14),
        BorderThickness = new Thickness(1),
        Background = Motion.Resource("SjFillControlBrush"),
        BorderBrush = Motion.Resource("SjStrokeBrush"),
    };
    internal static Border Chip(string text, bool accent)
    {
        var tint = new SolidColorBrush(Motion.HighContrast ? Microsoft.UI.Colors.Transparent : Motion.WithAlpha(Motion.AccentColor, 0.16));
        return new Border
        {
            Padding = new Thickness(12, 6, 12, 6),
            CornerRadius = new CornerRadius(14),
            BorderThickness = new Thickness(1),
            BorderBrush = Motion.Resource("SjStrokeBrush"),
            Background = accent ? tint : Motion.Resource("SjFillSelectedBrush"),
            HorizontalAlignment = HorizontalAlignment.Center,
            Child = new TextBlock { Text = text, FontSize = 13, Foreground = Motion.Resource("SjText1Brush") },
        };
    }
}
