using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Shanjie_UI.Models;

namespace Shanjie_UI.Controls;

public sealed partial class SymbolWidthEditor : UserControl
{
    public static readonly DependencyProperty FullWidthMaskProperty = DependencyProperty.Register(
        nameof(FullWidthMask), typeof(int), typeof(SymbolWidthEditor),
        new PropertyMetadata(0, (owner, _) => ((SymbolWidthEditor)owner).ApplyMask()));

    public static readonly DependencyProperty EtenProperty = DependencyProperty.Register(
        nameof(Eten), typeof(bool), typeof(SymbolWidthEditor),
        new PropertyMetadata(false, (owner, _) => ((SymbolWidthEditor)owner).ShowGroup()));

    public int FullWidthMask
    {
        get => (int)GetValue(FullWidthMaskProperty);
        set => SetValue(FullWidthMaskProperty, value);
    }

    public bool Eten
    {
        get => (bool)GetValue(EtenProperty);
        set => SetValue(EtenProperty, value);
    }

    readonly SymbolWidthKey[] keys = PunctuationKey.Bindings.Select(
        (binding, bit) => new SymbolWidthKey(bit, binding.Keycap, binding.Half)).ToArray();
    readonly int[] selectedBits = [1, 23]; // Shift+1 and the unshifted left bracket.
    bool showingWidth;

    public SymbolWidthEditor()
    {
        InitializeComponent();
        GroupOptions.RegisterPropertyChangedCallback(Segmented.SelectedIndexProperty, (_, _) => ShowGroup());
        WidthOptions.RegisterPropertyChangedCallback(Segmented.SelectedIndexProperty, (_, _) => ChangeWidth());
        ShowGroup();
        ApplyMask();
    }

    void ShowGroup()
    {
        int group = GroupOptions.SelectedIndex;
        var visible = keys.Where(key => (key.Bit < PunctuationKey.ShiftKeyCount) == (group == 0)
            && PunctuationKey.AvailableForLayout(key.Bit, Eten)).ToArray();
        KeyGrid.ItemsSource = visible;
        KeyGrid.SelectedItem = visible.FirstOrDefault(key => key.Bit == selectedBits[group]) ?? visible[0];
    }

    void SelectKey(object sender, SelectionChangedEventArgs args)
    {
        if (KeyGrid.SelectedItem is not SymbolWidthKey key) return;
        selectedBits[GroupOptions.SelectedIndex] = key.Bit;
        KeyLabel.Text = key.Shortcut;
        WidthOptions.SetLabels("半形 " + key.Half, "全形 " + key.Full);
        ShowWidth(key);
    }

    void ChangeWidth()
    {
        if (showingWidth || KeyGrid.SelectedItem is not SymbolWidthKey key) return;
        int bit = 1 << key.Bit;
        FullWidthMask = WidthOptions.SelectedIndex == 1 ? FullWidthMask | bit : FullWidthMask & ~bit;
    }

    void ApplyMask()
    {
        foreach (var key in keys)
            key.Wide = (FullWidthMask & (1 << key.Bit)) != 0;
        ResetButton.IsEnabled = FullWidthMask != 0;
        if (KeyGrid.SelectedItem is SymbolWidthKey selected)
            ShowWidth(selected);
    }

    void ShowWidth(SymbolWidthKey key)
    {
        showingWidth = true;
        WidthOptions.SelectedIndex = key.Wide ? 1 : 0;
        OutputLabel.Text = "輸出 " + key.Glyph;
        showingWidth = false;
    }

    void ResetWidths(object sender, RoutedEventArgs args) => FullWidthMask = 0;
}
