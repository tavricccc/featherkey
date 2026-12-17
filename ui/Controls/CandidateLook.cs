using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Shanjie_UI.Setup;
using Windows.UI;
namespace Shanjie_UI.Controls;

/// <summary>The candidate window's palette (`windows/src/candidate/palette.rs`) and list, drawn in XAML for the demos and the preview.</summary>
internal sealed record CandidateLook(Color Background, Color Border, Color Text, Color Label, Color Number, Color Mark, Color Divider)
{
    internal static CandidateLook Of(ElementTheme theme, bool pureBlack = false)
    {
        var accent = Motion.AccentColor;
        return theme == ElementTheme.Dark
            ? new(pureBlack ? Colors.Black : Argb(0.97, 0x1c1c20), Argb(0.08, 0xffffff), Argb(0.94, 0xffffff), Argb(0.64, 0xffffff), Argb(0.4, 0xffffff), Motion.WithAlpha(accent, 0.3), Argb(0.08, 0xffffff))
            : new(Argb(0.97, 0xf8f8fa), Argb(0.08, 0x000000), Argb(0.92, 0x141418), Argb(0.62, 0x141418), Argb(0.42, 0x141418), Motion.WithAlpha(accent, 0.14), Argb(0.06, 0x000000));
    }
    internal static Color Argb(double alpha, int rgb) => Color.FromArgb((byte)(alpha * 255), (byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb);

    /// <param name="word">The candidate text size; the rest keeps `measure.rs`'s proportions to it.</param>
    /// <param name="item">The height of one candidate.</param>
    internal StackPanel List(DemoList list, double word, double item)
    {
        var column = new StackPanel { Spacing = 2, Orientation = list.Layout == DemoLayout.Row ? Orientation.Horizontal : Orientation.Vertical };
        double label = Math.Max(8, word * 9 / 16);
        for (int i = 0; i < list.Items.Length; i++)
        {
            bool selected = i == list.Selected;
            TextBlock Piece(string text, double size, Color color) => new() { Text = text, FontSize = size, VerticalAlignment = VerticalAlignment.Center, Foreground = selected ? Motion.OnAccent : new SolidColorBrush(color) };
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = item * 0.2, VerticalAlignment = VerticalAlignment.Center };
            row.Children.Add(Piece((list.Shifted ? "⇧" : "") + (i + 1), label, Number));
            row.Children.Add(Piece(list.Items[i], word, Text));
            column.Children.Add(new Border { Height = item, CornerRadius = new CornerRadius(item / 2), Padding = new Thickness(item * 0.22, 0, item * 0.26, 0), Background = selected ? Motion.Accent : new SolidColorBrush(Colors.Transparent), Child = row });
        }
        return column;
    }
}
