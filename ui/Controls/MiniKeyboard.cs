using System.Numerics;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
namespace Shanjie_UI.Controls;

/// <summary>What the keys of the small keyboard say.</summary>
internal enum KeyFace { Standard, Eten, Latin }

/// <summary>
/// A small keyboard under a typing demo. <see cref="Light"/> takes what is being pressed — Zhuyin symbols and tones, or
/// the letters themselves — finds the keys on this layout and lights them, so one script fits every layout.
/// </summary>
internal sealed partial class MiniKeyboard : UserControl
{
    const double Key = 24, Gap = 3;
    const string Symbols = "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄧㄨㄩㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦˊˇˋ˙";
    // The physical key of each symbol above: upstream's KEYS_STANDARD and KEYS_ETEN with the tone keys after them.
    const string StandardKeys = "1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/-6347", EtenKeys = "bpmfdtnlvkhg7c,./j;'sexuaorwiqzy890-=2341";
    static readonly string[] Rows = ["1234567890-=", "qwertyuiop", "asdfghjkl;'", "zxcvbnm,./"];
    static readonly double[] Offsets = [0, 0.5, 0.75, 1.25];
    readonly Dictionary<char, (Border Cap, TextBlock Text)> keys = [];
    readonly string map;
    readonly List<char> lit = [];

    internal MiniKeyboard(KeyFace face)
    {
        IsTabStop = false; HorizontalAlignment = HorizontalAlignment.Center;
        map = face switch { KeyFace.Standard => StandardKeys, KeyFace.Eten => EtenKeys, _ => "" };
        var column = new StackPanel { Spacing = Gap };
        for (int i = 0; i < Rows.Length; i++)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = Gap };
            if (i == 3) Add(row, '⇧', "⇧", Offsets[i] * (Key + Gap) - Gap);
            else if (Offsets[i] > 0) row.Padding = new Thickness(Offsets[i] * (Key + Gap), 0, 0, 0);
            foreach (char key in Rows[i]) Add(row, key, Label(key), Key);
            column.Children.Add(row);
        }
        var last = new StackPanel { Orientation = Orientation.Horizontal, Padding = new Thickness(3.5 * (Key + Gap), 0, 0, 0) };
        Add(last, ' ', "", 5 * Key + 4 * Gap);
        column.Children.Add(last);
        Content = column;
        AutomationProperties.SetAccessibilityView(column, AccessibilityView.Raw);
    }
    string Label(char key)
    {
        int i = map.IndexOf(key);
        return i >= 0 ? Symbols[i].ToString() : key.ToString();
    }
    void Add(StackPanel row, char key, string label, double width)
    {
        var text = new TextBlock { Text = label, FontSize = 11, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, Foreground = Motion.Resource("SjText2Brush") };
        var cap = new Border { Width = width, Height = Key, CornerRadius = new CornerRadius(5), BorderThickness = new Thickness(1), Child = text, Background = Motion.Resource("SjFillControlBrush"), BorderBrush = Motion.Resource("SjStrokeBrush") };
        keys[key] = (cap, text); row.Children.Add(cap);
    }

    internal void Light(string pressed)
    {
        foreach (char key in lit) Paint(key, false);
        lit.Clear();
        foreach (char c in pressed)
        {
            int symbol = map.Length == 0 ? -1 : Symbols.IndexOf(c);
            char key = symbol >= 0 ? map[symbol] : c;
            if (!keys.ContainsKey(key)) continue;
            lit.Add(key); Paint(key, true);
        }
    }
    void Paint(char key, bool on)
    {
        var (cap, text) = keys[key];
        cap.Background = on ? Motion.Accent : Motion.Resource("SjFillControlBrush");
        text.Foreground = on ? Motion.OnAccent : Motion.Resource("SjText2Brush");
        if (!on || !Motion.Animated) return;
        var v = ElementCompositionPreview.GetElementVisual(cap); var c = v.Compositor;
        v.CenterPoint = new Vector3((float)cap.Width / 2, (float)Key / 2, 0);
        var press = c.CreateVector3KeyFrameAnimation();
        press.InsertKeyFrame(0.3f, new Vector3(0.84f, 0.84f, 1), Motion.Ease(c, Motion.Smooth));
        press.InsertKeyFrame(1, Vector3.One, Motion.Ease(c, Motion.Spring));
        press.Duration = Motion.Duration(Motion.Normal);
        v.StartAnimation("Scale", press);
    }
    internal IReadOnlyList<char> LitForVerification => lit;
}
