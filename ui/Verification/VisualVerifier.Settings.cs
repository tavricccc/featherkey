using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
using Shanjie_UI.Interop;
using Shanjie_UI.ViewModels;
using System.Text.Json;
using Windows.Graphics;
using Windows.Graphics.Imaging;
using Windows.Storage.Streams;
namespace Shanjie_UI.Verification;

/// Settings pages: disabled rows, symbol widths and the ACG pack date.
internal static partial class VisualVerifier
{
    private static async Task VerifyDisabledSettings(MainWindow settings, string output)
    {
        var disabled = new HashSet<string>();
        var values = new Dictionary<Controls.SettingToggle, bool>();
        void Check()
        {
            foreach (var row in Descendants(settings.CaptureElement).OfType<Controls.SettingRow>().Where(row => row.IsLoaded))
            {
                double opacity = row.IsEnabled ? 1 : 0.4;
                foreach (var text in Descendants(row).OfType<Microsoft.UI.Xaml.Controls.TextBlock>()
                    .Where(text => text.Text.Length > 0 && (text.Text == row.Label || text.Text == row.Description)))
                    if (Math.Abs(text.Opacity - opacity) > 0.01)
                        throw new InvalidDataException($"Initial disabled row is not dimmed: {row.Label}; opacity={text.Opacity}; enabled={row.IsEnabled}");
                foreach (var control in Descendants(row).OfType<Microsoft.UI.Xaml.Controls.Control>())
                {
                    if (!row.IsEnabled && control.IsEnabled)
                        throw new InvalidDataException("Disabled row contains an enabled control: " + row.Label);
                    if ((control is Controls.Switch or Controls.Segmented) && Math.Abs(control.Opacity - (control.IsEnabled ? 1 : 0.4)) > 0.01)
                        throw new InvalidDataException("Initial disabled control is not dimmed: " + row.Label);
                    if (!control.IsEnabled && control is Controls.Switch toggle)
                    {
                        bool before = toggle.IsOn;
                        var peer = Microsoft.UI.Xaml.Automation.Peers.FrameworkElementAutomationPeer.CreatePeerForElement(toggle);
                        (peer?.GetPattern(Microsoft.UI.Xaml.Automation.Peers.PatternInterface.Toggle) as Microsoft.UI.Xaml.Automation.Provider.IToggleProvider)?.Toggle();
                        if (toggle.IsOn != before || toggle.Focus(FocusState.Programmatic))
                            throw new InvalidDataException("Disabled switch accepted an action or focus: " + row.Label);
                    }
                }
                if (!row.IsEnabled)
                {
                    disabled.Add(row.Label);
                    if (row is Controls.SettingToggle toggle)
                    {
                        if (values.TryGetValue(toggle, out bool value) && value != toggle.IsOn)
                            throw new InvalidDataException("Disabled appearance changed a stored choice: " + row.Label);
                        values[toggle] = toggle.IsOn;
                    }
                }
            }
        }
        for (int page = 0; page <= MainWindow.Pages.About; page++)
        {
            settings.ShowSection(page); await Task.Delay(80); Check();
        }
        if (disabled.Count == 0) throw new InvalidDataException("The initial disabled-state fixture did not exercise dependent settings");
        foreach (bool enabled in new[] { true, false, true, false })
        {
            settings.Vm.ShiftToggle = enabled; settings.Vm.AddWord = enabled;
            settings.Vm.Demote = enabled; settings.Vm.Learning = enabled;
            await Task.Delay(80); Check();
        }
        settings.Vm.Load(); await Task.Delay(80); Check();
        File.WriteAllLines(Path.Combine(output, "disabled-rows.txt"), disabled.Order());
        settings.ShowSection(MainWindow.Pages.Keys); await Task.Delay(80);
        settings.CaptureElement.UpdateLayout();
        settings.ShowSection(MainWindow.Pages.General);
    }

    private static async Task VerifyPunctuationPage(MainWindow settings, string output)
    {
        var heading = (TextBlock)settings.FindName("PunctuationStyleHeading");
        var card = (Controls.SettingCard)settings.FindName("PunctuationStyleCard");
        var toggle = (Controls.SettingToggle)settings.FindName("HalfPunctuationToggle");
        var options = (Expander)settings.FindName("HalfPunctuationOptions");
        var keys = (ItemsControl)settings.FindName("HalfPunctuationKeys");
        var vm = settings.Vm;
        var original = (vm.HalfPunct, vm.Theme, vm.Interaction, vm.HasChanges, settings.AppWindow.Size);
        var stock = (Controls.Segmented)settings.FindName("StockPunctuationLayout");
        var layoutRow = (Controls.SettingRow)settings.FindName("PunctuationLayoutRow");

        // Microsoft keys default to stock marks (half-width list disabled) and can switch to Apple / McBopomofo.
        vm.Interaction = 0;
        vm.WindowsPunctuationLayout = 0;
        vm.HalfPunct = true;
        settings.ShowSection(MainWindow.Pages.Punctuation);
        await Task.Delay(120);
        settings.CaptureElement.UpdateLayout();
        if (heading.ActualHeight <= 0 || card.ActualHeight <= 0 || stock.Visibility != Visibility.Visible || !stock.IsEnabled
            || toggle.IsEnabled || options.Visibility != Visibility.Collapsed || !vm.HalfPunct)
            throw new InvalidDataException("Microsoft keys with stock punctuation must disable half-width marks and keep the setting");
        vm.WindowsPunctuationLayout = 1;
        await Task.Delay(80);
        if (string.IsNullOrEmpty(layoutRow.Description) || !toggle.IsEnabled || options.Visibility != Visibility.Visible)
            throw new InvalidDataException("Microsoft keys with Apple punctuation must enable half-width marks and show explanation");
        vm.WindowsPunctuationLayout = 0;
        vm.Interaction = 1;
        await Task.Delay(80);
        if (stock.Visibility != Visibility.Collapsed || !string.IsNullOrEmpty(layoutRow.Description) || !toggle.IsEnabled)
            throw new InvalidDataException("Space-selection keys must offer the punctuation choices");
        vm.HalfPunct = false;
        vm.Theme = 2;
        settings.AppWindow.Resize(new SizeInt32(840, 860));
        settings.ShowSection(MainWindow.Pages.Punctuation);
        await Task.Delay(120);
        settings.CaptureElement.UpdateLayout();
        if (heading.ActualHeight <= 0 || heading.TransformToVisual(card).TransformPoint(default).Y >= 0
            || !ReferenceEquals(options.Parent, card) || options.Visibility != Visibility.Collapsed)
            throw new InvalidDataException("The punctuation heading and closed half-width options must belong to the same section");
        settings.CaptureElement.UpdateLayout();

        toggle.SetToggleForVerification(true);
        await Task.Delay(100);
        if (!vm.HalfPunct || options.Visibility != Visibility.Visible || options.IsExpanded)
            throw new InvalidDataException("Half-width punctuation options must appear collapsed when enabled");
        options.IsExpanded = true;
        await Task.Delay(180);
        settings.CaptureElement.UpdateLayout();
        var bounds = options.TransformToVisual(card).TransformBounds(new Windows.Foundation.Rect(0, 0, options.ActualWidth, options.ActualHeight));
        if (keys.Items.Count != 27 || keys.ActualHeight <= 0 || bounds.Left < 0 || bounds.Right > card.ActualWidth + 1)
            throw new InvalidDataException("The half-width punctuation grid must fit the settings card");
        settings.CaptureElement.UpdateLayout();

        options.IsExpanded = false;
        (vm.HalfPunct, vm.Theme, vm.Interaction, vm.HasChanges) = (original.HalfPunct, original.Theme, original.Interaction, original.HasChanges);
        settings.AppWindow.Resize(original.Size);
        settings.ShowSection(MainWindow.Pages.General);
    }

    private static async Task VerifyWindowsSymbolWidth(MainWindow settings)
    {
        var vm = settings.Vm;
        settings.LoadProfile(true);
        settings.ShowSection(MainWindow.Pages.Punctuation);
        var toggle = (Controls.SettingToggle)settings.FindName("WindowsSymbolWidthToggle");
        var editor = (Controls.SymbolWidthEditor)settings.FindName("WindowsSymbolWidthEditor");
        var group = (Controls.Segmented)editor.FindName("GroupOptions");
        var grid = (GridView)editor.FindName("KeyGrid");
        var width = (Controls.Segmented)editor.FindName("WidthOptions");
        await Task.Delay(80);
        if (toggle.Visibility != Visibility.Visible || !toggle.IsEnabled || toggle.IsOn
            || editor.Visibility != Visibility.Collapsed || vm.WindowsFullPunctMask != 0)
            throw new InvalidDataException("Microsoft symbol width must start disabled with the editor closed");

        toggle.SetToggleForVerification(true);
        await Task.Delay(80);
        if (!vm.WindowsCustomPunct || editor.Visibility != Visibility.Visible || grid.Items.Count != 21
            || width.SelectedIndex != 0 || !width.TrySelect(1) || vm.WindowsFullPunctMask != 2)
            throw new InvalidDataException("Shift+1 did not get its own full-width choice");
        if (!group.TrySelect(1) || width.SelectedIndex != 0 || !width.TrySelect(1))
            throw new InvalidDataException("The unshifted bracket did not get its own choice");
        const int selectedWidths = (1 << 1) | (1 << 23);
        if (vm.WindowsFullPunctMask != selectedWidths)
            throw new InvalidDataException("Changing groups replaced a saved symbol choice");

        toggle.SetToggleForVerification(false);
        vm.Save();
        vm.Load();
        if (toggle.IsOn || editor.Visibility != Visibility.Collapsed || vm.WindowsFullPunctMask != selectedWidths)
            throw new InvalidDataException("Disabling symbol customization lost the selected widths");
        toggle.SetToggleForVerification(true);
        vm.Save();
        vm.Load();
        if (!toggle.IsOn || editor.Visibility != Visibility.Visible || width.SelectedIndex != 1
            || vm.WindowsFullPunctMask != selectedWidths || !group.TrySelect(0) || width.SelectedIndex != 1)
            throw new InvalidDataException("Re-enabling symbol customization did not restore both saved choices");

        var pipe = grid.Items.OfType<Models.SymbolWidthKey>().Single(key => key.Bit == 15);
        grid.SelectedItem = pipe;
        if (width.SelectedIndex != 0 || width.IsOptionEnabled(2))
            throw new InvalidDataException("The pipe symbol changed the two width choices");
        vm.Interaction = 1;
        if (toggle.Visibility != Visibility.Collapsed || editor.Visibility != Visibility.Collapsed)
            throw new InvalidDataException("The Microsoft symbol-width controls must belong to the Microsoft scheme");

        settings.LoadProfile(true);
        vm.Save();
        vm.Load();
        settings.ShowSection(MainWindow.Pages.General);
    }

    private static void VerifyAcgSourceDate(MainWindow settings, string output)
    {
        string installedPath = Path.Combine(AppContext.BaseDirectory, "..", "data", "packs", "acg.json");
        using var metadata = JsonDocument.Parse(File.ReadAllText(installedPath));
        string revision = metadata.RootElement.GetProperty("latest_source_revision").GetString()!;
        var toggle = (Controls.SettingToggle)settings.FindName("AcgPackToggle");
        string missingPath = Path.Combine(output, "missing-acg.json");
        string originalDescription = SettingsViewModel.DescribeAcgPack(missingPath);
        string invalidPath = Path.Combine(output, "invalid-acg.json");
        File.WriteAllText(invalidPath, """{"latest_source_revision":"2026-99-99T12:00:00Z"}""");
        if (SettingsViewModel.DescribeAcgPack(invalidPath) != originalDescription || originalDescription.Contains("資料更新至"))
            throw new InvalidDataException("Unavailable ACG metadata must omit the date");

        string expected = originalDescription + " 資料更新至 " + revision[..10] + "（維基百科）。";
        if (toggle.Description != expected)
            throw new InvalidDataException("The ACG setting did not display the shipped pack date");
        bool enabled = settings.Vm.AcgPack;
        bool changed = settings.Vm.HasChanges;
        settings.Vm.AcgPack = false;
        if (toggle.Description != expected)
            throw new InvalidDataException("The ACG date disappeared when the pack was disabled");
        settings.Vm.AcgPack = enabled;
        settings.Vm.HasChanges = changed;
    }
}
