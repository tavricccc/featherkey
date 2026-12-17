using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Shanjie_UI.Models;
using Shanjie_UI.Setup;
using Windows.UI;
namespace Shanjie_UI.Controls;

/// <summary>
/// What the look answers give, on the same card as the typing demos: the candidate window under a line of text at its
/// real size, or a small glass window over a page of grey text. The theme and the accent are the window's own, which previews the same answers.
/// </summary>
internal sealed partial class AppearancePreview : UserControl
{
    const double SceneHeight = 260;
    /// `TINT_FLOOR` and `LUMINOSITY_OPACITY` in windows/src/glass.rs. The blur is left out, so the lines behind stay readable as lines.
    const double TintFloor = 0.68, Luminosity = 0.38;
    readonly bool window;
    readonly Grid stage = new();

    /// <param name="window">Shows a glass window instead of the candidate window.</param>
    internal AppearancePreview(bool window, ProfileDocument document)
    {
        this.window = window; IsTabStop = false; Height = SceneHeight;
        Content = new Border { CornerRadius = new CornerRadius(12), BorderThickness = new Thickness(1), Background = Motion.Resource("SjFillControlBrush"), BorderBrush = Motion.Resource("SjStrokeBrush"), Child = stage };
        AutomationProperties.SetName(this, window ? "視窗外觀預覽" : "選字框外觀預覽");
        AutomationProperties.SetAccessibilityView(stage, AccessibilityView.Raw);
        Show(document);
    }
    /// Lines of a document, as plain bars: something for the glass to let through or hide.
    static StackPanel Document()
    {
        var ink = new SolidColorBrush(CandidateLook.Argb(0.34, Motion.Theme == ElementTheme.Dark ? 0xffffff : 0x141418));
        var lines = new StackPanel { Spacing = 18, Margin = new Thickness(14, 16, 14, 0) };
        foreach (double right in new double[] { 0, 14, 4, 190, 8, 0, 18, 6, 130 })
            lines.Children.Add(new Border { Height = 7, CornerRadius = new CornerRadius(3.5), Margin = new Thickness(0, 0, right, 0), Background = ink });
        return lines;
    }

    internal void Show(ProfileDocument document)
    {
        stage.Children.Clear();
        bool black = Motion.Theme == ElementTheme.Dark && document.Flag("appearance", "pure_black", false);
        if (window) stage.Children.Add(Document());
        stage.Children.Add(window ? Glass(document.Number("appearance", "glass_tint", 42) / 100.0, black) : Candidates(document, black));
    }
    static StackPanel Candidates(ProfileDocument document, bool black)
    {
        bool dark = Motion.Theme == ElementTheme.Dark;
        var ink = CandidateLook.Argb(0.92, dark ? 0xffffff : 0x141418);
        var line = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
        line.Children.Add(new TextBlock { Text = "你好", FontSize = 16, TextDecorations = Windows.UI.Text.TextDecorations.Underline, Foreground = new SolidColorBrush(ink), VerticalAlignment = VerticalAlignment.Center });
        line.Children.Add(new Rectangle { Width = 1.5, Height = 19, Margin = new Thickness(2, 0, 0, 0), Fill = new SolidColorBrush(ink), VerticalAlignment = VerticalAlignment.Center });
        var page = new Border { Height = 40, CornerRadius = new CornerRadius(8), BorderThickness = new Thickness(1), Padding = new Thickness(10, 0, 10, 0), Background = Motion.Resource("SjFillSelectedBrush"), BorderBrush = Motion.Resource("SjStrokeBrush"), Child = line };

        double size = Math.Clamp(document.Number("appearance", "font_size", 16), 14, 32), ratio = size / 16;
        bool across = document.Read("candidates", "layout", "vertical") == "horizontal";
        var look = CandidateLook.Of(Motion.Theme, black);
        var list = look.List(new(["你好", "妳好", "好"], 0, across ? DemoLayout.Row : DemoLayout.Rows), size, 24 * ratio);
        var surface = new Border
        {
            HorizontalAlignment = HorizontalAlignment.Left,
            Margin = new Thickness(6, 6, 0, 0),
            Padding = new Thickness(3 * ratio),
            CornerRadius = new CornerRadius(Math.Min(15 * ratio, 24)),
            BorderThickness = new Thickness(0.5),
            Background = new SolidColorBrush(look.Background),
            BorderBrush = new SolidColorBrush(look.Border),
            Child = list,
        };
        return new StackPanel { Margin = new Thickness(12), Children = { page, surface } };
    }
    static Border Glass(double density, bool black)
    {
        bool dark = Motion.Theme == ElementTheme.Dark;
        Color light = CandidateLook.Argb(Luminosity, dark ? 0x0a0a0c : 0xffffff), tint = CandidateLook.Argb(TintFloor + (1 - TintFloor) * Math.Clamp(density, 0, 1), dark ? 0x1c1c20 : 0xf6f6f8);
        var rows = new StackPanel { Spacing = 10, Margin = new Thickness(18, 16, 18, 18) };
        rows.Children.Add(new TextBlock { Text = "輕羽輸入法設定", FontSize = 14, FontWeight = FontWeights.SemiBold, Margin = new Thickness(0, 0, 0, 4), Foreground = Motion.Resource("SjText1Brush") });
        foreach (bool on in new[] { true, false, true })
        {
            var row = new Grid { Height = 42, CornerRadius = new CornerRadius(10), Padding = new Thickness(12, 0, 12, 0), Background = Motion.Resource("SjFillControlBrush") };
            row.Children.Add(new Border { Width = on ? 96 : 70, Height = 8, CornerRadius = new CornerRadius(4), HorizontalAlignment = HorizontalAlignment.Left, Background = Motion.Resource("SjText3Brush") });
            var knob = new Ellipse { Width = 14, Height = 14, Margin = new Thickness(3, 0, 3, 0), HorizontalAlignment = on ? HorizontalAlignment.Right : HorizontalAlignment.Left, Fill = on ? Motion.OnAccent : Motion.Resource("SjText2Brush") };
            row.Children.Add(new Border { Width = 36, Height = 20, CornerRadius = new CornerRadius(10), HorizontalAlignment = HorizontalAlignment.Right, Background = on ? Motion.Accent : Motion.Resource("SjStrokeBrush"), Child = knob });
            rows.Children.Add(row);
        }
        Brush Layer(Color color) => new SolidColorBrush(black ? Microsoft.UI.Colors.Black : color);
        var corner = new CornerRadius(18);
        return new Border { CornerRadius = corner, Margin = new Thickness(36, 0, 36, 0), VerticalAlignment = VerticalAlignment.Center, Background = Layer(light), Child = new Border { CornerRadius = corner, Background = Layer(tint), BorderThickness = new Thickness(1), BorderBrush = Motion.Resource("SjStrokeBrush"), Child = rows } };
    }
}
