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
internal static class VisualVerifier
{
    /// A rescan after download rebuilds the list; the selector must still show the draft model, without prompting or saving.
    private static async Task VerifyModelRescans(MainWindow settings)
    {
        var installed = settings.Vm.AvailableModels.ToList();
        Models.ModelChoice a = new("fixture-a", "測試配套 A（已下載）"), b = new("fixture-b", "測試配套 B（已下載）");
        b=b with{InstalledSpec=Models.ModelCatalog.Known()[0]};
        settings.Vm.RefreshModels(new[] { a, b }); settings.Vm.SelectModel(b.Id); settings.Vm.DictionaryText = "ㄇㄠ 貓";
        string draft = settings.Vm.DictionaryText; byte[] saved = File.ReadAllBytes(Models.ProfileStore.Path);
        async Task Expect(string id, string what)
        {
            await Task.Delay(60);
            if (settings.ShownModelForVerification != id || settings.Vm.ModelId != b.Id || settings.Vm.DictionaryText != draft || !settings.Vm.HasChanges)
                throw new InvalidDataException(what + $": shown={settings.ShownModelForVerification}, draft={settings.Vm.ModelId}");
        }
        await Expect(b.Id, "Selector after selection");
        settings.Vm.RefreshModels(new[] { a, b }); await Expect(b.Id, "Rescan with the same index");
        settings.ShowSection(MainWindow.Pages.Appearance); await Task.Delay(60); settings.Vm.RefreshModels(new[] { a, b });
        settings.ShowSection(MainWindow.Pages.General); await Expect(b.Id, "Rescan while another category is shown");
        settings.Vm.RefreshModels(new[] { a, b }); settings.Vm.RefreshModels(new[] { a, b }); await Expect(b.Id, "Consecutive rescans");
        settings.Vm.RefreshModels(new[] { b, a }); await Expect(b.Id, "Reordered list");
        if (settings.Vm.ModelVariant != 1) throw new InvalidDataException("Reordered list kept a stale index");
        settings.Vm.RefreshModels(new[] { a });
        if (settings.Vm.ModelId != b.Id || !settings.Vm.ModelHelp.Contains("不存在")) throw new InvalidDataException("Missing model lost the draft or its fallback notice");
        settings.Vm.RefreshModels(new[] { a, b }); await Expect(b.Id, "Model listed again");
        if (!File.ReadAllBytes(Models.ProfileStore.Path).SequenceEqual(saved)) throw new InvalidDataException("Rescans saved the profile");
        settings.Vm.Status = ""; settings.ShowModelNotice();
        if (!settings.Vm.Status.Contains("目前使用「" + b.Name)) throw new InvalidDataException("An older chosen model did not point to the built-in set");
        if (!Models.ModelCatalog.TakeSwitchOffer(b) || Models.ModelCatalog.TakeSwitchOffer(b)) throw new InvalidDataException("Switching to the built-in set was not offered exactly once");
        string note = Path.Combine(Path.GetDirectoryName(Models.ProfileStore.Path)!, "model-retired.txt");
        File.WriteAllText(note, "model-v5-classes-v3"); settings.Vm.Status = ""; settings.ShowModelNotice();
        if (!settings.Vm.Status.Contains("不再支援先前選用的模型「model-v5-classes-v3」") || File.Exists(note)) throw new InvalidDataException("Retired model notice was not shown once");
        settings.Vm.RefreshModels(installed.Where(m => m.Id != Models.ModelCatalog.Builtin)); settings.Vm.Load();
    }
    private static void VerifyCatalogText()
    {
        var time = Models.ModelCatalog.ListTime(DateTimeOffset.Parse("2026-10-30T06:05:00Z"), false);
        if (time != "清單更新時間：2026/10/30 14:05（臺灣時間 UTC+8）") throw new InvalidDataException("List time is not Taiwan time: " + time);
        if (!Models.ModelCatalog.ListTime(DateTimeOffset.Parse("2026-10-30T14:05:00+08:00"), true).EndsWith("・快取")) throw new InvalidDataException("Cached list time is not marked");
        if (!Models.ModelCatalog.ListTime(null, false).Contains("未知")) throw new InvalidDataException("Missing list time is not marked unknown");
        string longName = string.Concat(Enumerable.Repeat("SJ-LM-7＋SJ-WC-6＋語意重排＋常談 很長的配套名稱 ", 4));
        var item = MainWindow.CatalogItem(new(longName, "可下載", null, true, string.Join("、", Enumerable.Repeat("輸入法實測退步：較長的評測備註標題", 4))));
        foreach (double width in new[] { 240d, 520d })
        {
            item.Measure(new Windows.Foundation.Size(width, double.PositiveInfinity));
            if (item.DesiredSize.Width > width + 0.5 || item.DesiredSize.Height < 80) throw new InvalidDataException($"Catalog row does not wrap at {width}: {item.DesiredSize}");
        }
    }
    private static async Task VerifyZhuyinMode(MainWindow settings, string output)
    {
        var selector = (Controls.Segmented)settings.FindName("OutputModeSelector");
        foreach (bool windows in new[] { true, false })
        {
            settings.LoadProfile(windows);
            var installed = settings.InstalledOptionsForVerification;
            settings.Vm.Keyboard = 0; settings.Vm.Save(); settings.Vm.Load();
            settings.ShowSection(MainWindow.Pages.Composition); await Task.Delay(100);
            if (selector.SelectedIndex != 0 || settings.Vm.ZhuyinOnly) throw new InvalidDataException("Text output did not default to the normal mode");
            var saved = File.ReadAllBytes(Models.ProfileStore.Path);
            if (!selector.TrySelect(1)) throw new InvalidDataException("Pure Zhuyin cannot be selected");
            await Task.Delay(60);
            if (!settings.Vm.ZhuyinOnly || !settings.Vm.HasChanges || !File.ReadAllBytes(Models.ProfileStore.Path).SequenceEqual(saved))
                throw new InvalidDataException("Pure Zhuyin choice did not remain an unsaved draft");
            foreach (int keyboard in new[] { 0, 1, 2, 3, 4, 0 }.Where(k => (k != 1 || installed.standard) && (k != 2 || installed.eten)))
            {
                settings.Vm.Keyboard = keyboard; await Task.Delay(60);
                if (selector.IsOptionEnabled(1) != (keyboard < 3) || !selector.IsOptionEnabled(2)
                    || selector.SelectedIndex != (keyboard < 3 ? 1 : 0))
                    throw new InvalidDataException("The output selector did not reflect the current keyboard");
                if (keyboard >= 3 && selector.TrySelect(1)) throw new InvalidDataException("Pinyin allowed the pure Zhuyin option");
                settings.Vm.Save(); settings.Vm.Load(); await Task.Delay(60);
                if (!settings.Vm.ZhuyinOnly) throw new InvalidDataException("Reload lost the pure Zhuyin preference");
            }
            if (!settings.Vm.ExportPreset("純注音").Contains("zhuyin_only=1")) throw new InvalidDataException("Shared preset lost pure Zhuyin");
            if (windows) foreach (int theme in new[] { 1, 2 })
            {
                settings.Vm.Theme = theme; await Task.Delay(100);
                settings.CaptureElement.UpdateLayout();
            }

            settings.Vm.Keyboard = 3; await Task.Delay(60);
            if (!selector.TrySelect(2)) throw new InvalidDataException("Pinyin could not select simplified output");
            settings.Vm.Save(); settings.Vm.Load(); await Task.Delay(60);
            var profile = Models.ProfileStore.Load();
            if (selector.SelectedIndex != 2 || profile.Flag("input", "zhuyin_only", true) || !profile.Flag("input", "simplified_output", false))
                throw new InvalidDataException("Simplified output did not save as the only selected mode");

            // Older test builds could save both output flags. Read the effective choice for the keyboard.
            foreach (int keyboard in new[] { 0, 3 })
            {
                profile.Set("input", "keyboard", keyboard);
                profile.Set("input", "zhuyin_only", true);
                profile.Set("input", "simplified_output", true);
                Models.ProfileStore.Save(profile.ToString());
                settings.Vm.Load(); await Task.Delay(60);
                if (selector.SelectedIndex != (keyboard == 0 ? 1 : 2)) throw new InvalidDataException("Conflicting old output settings loaded the wrong mode");
                settings.Vm.Save();
                var resolved = Models.ProfileStore.Load();
                if (resolved.Flag("input", "zhuyin_only", false) != (keyboard == 0)
                    || resolved.Flag("input", "simplified_output", false) != (keyboard == 3))
                    throw new InvalidDataException("Saving retained both old output flags");
            }

            if (!selector.TrySelect(0)) throw new InvalidDataException("Default output could not be selected");
            settings.Vm.Save(); settings.Vm.Load(); await Task.Delay(60);
            profile = Models.ProfileStore.Load();
            if (selector.SelectedIndex != 0 || profile.Flag("input", "zhuyin_only", true) || profile.Flag("input", "simplified_output", true))
                throw new InvalidDataException("Default output did not clear the output overrides");
        }
    }
    private static async Task VerifyMixedEnglishWriting(MainWindow settings, string output)
    {
        var toggle = (Controls.SettingToggle)settings.FindName("MixedEnglishWritingToggle");
        foreach (bool windows in new[] { true, false })
        {
            settings.LoadProfile(windows);
            var installed = settings.InstalledOptionsForVerification;
            settings.Vm.Keyboard = 0; settings.Vm.Save(); settings.Vm.Load();
            settings.ShowSection(MainWindow.Pages.English); await Task.Delay(100);
            if (!settings.Vm.MixedEnglishWriting || !toggle.IsOn) throw new InvalidDataException("Raw-key mixing official writing is not enabled by default");
            foreach (int mode in new[] { 0, 2, 1 })
            {
                settings.SetMixedModeForVerification(mode); await Task.Delay(60);
                if (toggle.IsEnabled != (mode == 1)) throw new InvalidDataException($"Raw-key mixing official writing enabled state failed for mode {mode}");
            }
            settings.Vm.Save(); settings.Vm.Load(); await Task.Delay(60);
            var saved = File.ReadAllBytes(Models.ProfileStore.Path);
            toggle.SetToggleForVerification(false); await Task.Delay(60);
            if (settings.Vm.MixedEnglishWriting || toggle.IsOn || !settings.Vm.HasChanges || !File.ReadAllBytes(Models.ProfileStore.Path).SequenceEqual(saved))
                throw new InvalidDataException("Raw-key mixing official writing toggle did not remain an unsaved draft");
            foreach (int keyboard in new[] { 0, 1, 2, 3, 4, 0 }.Where(k => (k != 1 || installed.standard) && (k != 2 || installed.eten)))
            {
                settings.Vm.Keyboard = keyboard; await Task.Delay(60);
                if (toggle.IsEnabled != (keyboard < 3)) throw new InvalidDataException($"Raw-key mixing official writing availability failed for keyboard {keyboard}");
                settings.Vm.Save(); settings.Vm.Load(); await Task.Delay(60);
                if (settings.Vm.MixedEnglishWriting || toggle.IsOn || Models.ProfileStore.Load().Flag("input", "mixed_english_writing", true))
                    throw new InvalidDataException("Reload lost raw-key mixing official writing opt-out preference");
            }
            string exported = settings.Vm.ExportPreset("原鍵混打保留原樣");
            if (!exported.Contains("mixed_english_writing=0")) throw new InvalidDataException("Shared preset lost mixed_english_writing=0");
            if (windows)
            {
                settings.LoadProfile(true);
                if (!settings.Vm.MixedEnglishWriting) throw new InvalidDataException("Windows preset did not reset mixed_english_writing to default on");
                settings.Vm.ImportPreset(exported, "mixed-writing-fallback");
                if (settings.Vm.MixedEnglishWriting || settings.Vm.MixedMode != 1) throw new InvalidDataException("Shared preset import lost mixed_english_writing=0");
                settings.Vm.Save(); settings.Vm.Load(); await Task.Delay(60);
            }
            toggle.SetToggleForVerification(true); await Task.Delay(60);
            settings.Vm.Save(); settings.Vm.Load(); await Task.Delay(60);
            if (!settings.Vm.MixedEnglishWriting || !toggle.IsOn || !Models.ProfileStore.Load().Flag("input", "mixed_english_writing", false))
                throw new InvalidDataException("Raw-key mixing official writing re-enable was not saved");
            settings.LoadProfile(windows); settings.Vm.Save(); settings.Vm.Load();
        }
        _ = output;
    }
    private static async Task VerifyAboutModels(MainWindow settings, string output, string? feature = null)
    {
        // GitHub's account type alone does not exclude automation accounts using a regular User account.
        var catalog = Models.Contributors.Catalog;
        var sample = catalog.Contributors.Take(2).Reverse().Concat(new[] {
            new Models.Contributor("Claude", "Automation", 10000, "User", ""),
            new Models.Contributor("github", "Automation", 10000, "User", ""),
            new Models.Contributor("example[bot]", "Automation", 10000, "User", ""),
            new Models.Contributor("automation", "Automation", 10000, "Bot", "") }).ToList();
        var filtered = Models.Contributors.Parse(System.Text.Json.JsonSerializer.Serialize(catalog with { Contributors = sample }, Models.WebJson.Default.ContributorCatalog));
        if (!filtered.Contributors.SequenceEqual(catalog.Contributors.Take(2))) throw new InvalidDataException("Contributor sorting or bot exclusion failed");
        // The maintainer stays first even with fewer commits; everyone else, the upstream author included, follows by commit count.
        var ranked = Models.Contributors.Parse(System.Text.Json.JsonSerializer.Serialize(catalog with { Contributors = catalog.Contributors.Select(p => p.Maintainer ? p with { Contributions = 1 } : p).Reverse().ToList() }, Models.WebJson.Default.ContributorCatalog));
        if (!ranked.Contributors[0].Maintainer || ranked.Contributors.Skip(1).Zip(ranked.Contributors.Skip(2)).Any(pair => pair.First.Contributions < pair.Second.Contributions))
            throw new InvalidDataException("Contributor order failed");
        var credits = (Controls.ContributorsView)settings.FindName("ContributorsList");
        if (credits.Faces.Count != catalog.Contributors.Count) throw new InvalidDataException("Contributor list is incomplete");
        var picker = (Controls.ModelPicker)settings.FindName("ModelSelector");
        var installed = settings.Vm.AvailableModels.ToList();
        string chosen = settings.Vm.ModelId;
        var models = Enumerable.Range(0, 12).Select(i => new Models.ModelChoice($"fixture-{i}",
            string.Concat(Enumerable.Repeat("SJ-LM-7＋SJ-WC-6＋SJ-SR-8＋SJ-Colloquial-4 ", 3)) + $"（配套 {i}）")).ToList();
        settings.Vm.RefreshModels(models); settings.Vm.SelectModel(models[^1].Id);
        foreach (int theme in new[] { 1, 2 })
        {
            settings.Vm.Theme = theme;
            settings.ShowSection(MainWindow.Pages.About); await Task.Delay(250);
            for (int i = 0; i < (feature == "model-picker" ? 0 : credits.Faces.Count); i++)
            {
                var face = credits.Faces[i];
                var person = catalog.Contributors[i];
                var portrait = (BitmapImage)((Microsoft.UI.Xaml.Media.ImageBrush)face.Fill).ImageSource;
                for (int attempt = 0; portrait.PixelWidth == 0 && attempt < 50; attempt++) await Task.Delay(100);
                if (portrait.PixelWidth == 0 || portrait.UriSource != person.Portrait)
                    throw new InvalidDataException("Bundled contributor portrait failed: " + person.Login);
                if (face.Parent is not HyperlinkButton link || link.NavigateUri != new Uri($"https://github.com/{person.Login}")
                    || AutomationProperties.GetName(link) != person.Name)
                    throw new InvalidDataException("Contributor portrait does not open the GitHub profile: " + person.Login);
                if (ToolTipService.GetToolTip(link) is not ToolTip tip || tip.Content is not StackPanel details
                    || details.Children.Count != 2 || details.Children[0] is not Microsoft.UI.Xaml.Shapes.Ellipse avatar
                    || details.Children[1] is not TextBlock caption)
                    throw new InvalidDataException("Contributor portrait has no tooltip: " + person.Login);
                if (avatar.Width <= face.Width || ((Microsoft.UI.Xaml.Media.ImageBrush)avatar.Fill).ImageSource != portrait || caption.Text != person.Name)
                    throw new InvalidDataException("Contributor tooltip is incorrect: " + person.Login);
                if (feature == "contributors")
                {
                    tip.XamlRoot = face.XamlRoot;
                    tip.PlacementTarget = link;
                    tip.IsOpen = true;
                    await Task.Delay(200);
                    if (tip.ActualWidth <= 0 || tip.ActualHeight <= 0 || tip.ActualTheme != face.ActualTheme)
                        throw new InvalidDataException($"Contributor tooltip did not render in the window theme: {person.Login}, {tip.ActualWidth}×{tip.ActualHeight}, {tip.ActualTheme}/{face.ActualTheme}");
                    tip.IsOpen = false;
                }
            }
            if (feature != "model-picker") settings.CaptureElement.UpdateLayout();
            foreach (int width in feature == "contributors" ? Array.Empty<int>() : new[] { 840, 1000 })
            {
                settings.AppWindow.Resize(new Windows.Graphics.SizeInt32(width, 680));
                settings.ShowModelOptions(); await Task.Delay(200);
                var selected = (Microsoft.UI.Xaml.Controls.TextBlock)picker.FindName("SelectedName");
                var scroll = (Microsoft.UI.Xaml.Controls.ScrollViewer)settings.FindName("ContentScroll");
                var bounds = picker.TransformToVisual(scroll).TransformBounds(new Windows.Foundation.Rect(0, 0, picker.ActualWidth, picker.ActualHeight));
                if (selected.Text != models[^1].Name || selected.ActualHeight < selected.FontSize * 1.5 || bounds.Right > scroll.ActualWidth + 1 || bounds.Left < 0)
                    throw new InvalidDataException($"Model name does not wrap within the card at {width}: bounds={bounds}, viewport={scroll.ActualWidth}, text={selected.ActualWidth}×{selected.ActualHeight}, shown={selected.Text}");
                picker.ShowOptions(); await Task.Delay(250);
                var choices = picker.OptionsForVerification;
                if (choices.ActualWidth > picker.ActualWidth || choices.ActualHeight > 320 || choices.SelectedIndex != picker.SelectedIndex || choices.Items.Count != models.Count + 1)
                    throw new InvalidDataException("Model menu does not fit its button or preserve the selected model");
                // The FlyoutPresenter has its own ScrollViewer outside the ListView.
                for (DependencyObject parent = choices; parent is not null; parent = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetParent(parent))
                    if (parent is Microsoft.UI.Xaml.Controls.ScrollViewer viewport && viewport.ScrollableWidth > 0.5)
                        throw new InvalidDataException($"Model menu has horizontal overflow: {viewport.ScrollableWidth}");
                ((FrameworkElement)choices.Parent).UpdateLayout();
                picker.CloseOptions();
                settings.CaptureElement.UpdateLayout();
            }
        }
        settings.Vm.RefreshModels(installed.Where(m => m.Id != Models.ModelCatalog.Builtin)); settings.Vm.SelectModel(chosen);
        settings.AppWindow.Resize(new Windows.Graphics.SizeInt32(840, 680)); settings.Vm.Load();
    }
    private static IEnumerable<DependencyObject> Descendants(DependencyObject root)
    {
        for (int i = 0; i < Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChildrenCount(root); i++)
        {
            var child = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChild(root, i);
            yield return child;
            foreach (var descendant in Descendants(child)) yield return descendant;
        }
    }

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
        settings.ShowSection(MainWindow.Pages.Composition); await Task.Delay(80);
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
        var original = (vm.Keyboard, vm.HalfPunct, vm.Theme, vm.Interaction, vm.HasChanges, settings.AppWindow.Size);
        var stock = (Controls.Segmented)settings.FindName("StockPunctuationLayout");
        var layoutRow = (Controls.SettingRow)settings.FindName("PunctuationLayoutRow");

        // Microsoft keys use the stock marks: the page still shows the settings, fixed and explained, never empty.
        vm.Keyboard = 0;
        vm.Interaction = 0;
        vm.HalfPunct = true;
        settings.ShowSection(MainWindow.Pages.Punctuation);
        await Task.Delay(120);
        settings.CaptureElement.UpdateLayout();
        if (heading.ActualHeight <= 0 || card.ActualHeight <= 0 || stock.Visibility != Visibility.Visible || stock.IsEnabled
            || string.IsNullOrEmpty(layoutRow.Description) || toggle.IsEnabled || options.Visibility != Visibility.Collapsed || !vm.HalfPunct)
            throw new InvalidDataException("Microsoft keys must show the stock punctuation, disable half-width marks and keep the setting");
        vm.Interaction = 1;
        await Task.Delay(80);
        if (stock.Visibility != Visibility.Collapsed || !string.IsNullOrEmpty(layoutRow.Description) || !toggle.IsEnabled)
            throw new InvalidDataException("Space-selection keys must offer the punctuation choices");
        vm.Keyboard = 0;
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

        vm.Keyboard = 3;
        await Task.Delay(80);
        if (toggle.IsEnabled || options.Visibility != Visibility.Collapsed || !vm.HalfPunct)
            throw new InvalidDataException("Pinyin must hide the Zhuyin-only options and retain the setting");
        options.IsExpanded = false;
        (vm.Keyboard, vm.HalfPunct, vm.Theme, vm.Interaction, vm.HasChanges) = (original.Keyboard, original.HalfPunct, original.Theme, original.Interaction, original.HasChanges);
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

    public static async Task Run(MainWindow settings, string output, string? feature = null)
    {
        // Keep verification away from the user's windows and never activate the test surfaces.
        settings.AppWindow.Move(new PointInt32(-12000, -12000)); settings.AppWindow.Show(false);
        await Task.Delay(500);
        Directory.CreateDirectory(Path.GetDirectoryName(Models.ProfileStore.Path)!);
        if (feature is "about-models" or "contributors" or "model-picker")
        {
            settings.Vm.Save();
            if (feature == "about-models") await VerifyModelRescans(settings);
            await VerifyAboutModels(settings, output, feature);
            settings.Close(); return;
        }
        if (feature is null or "acg-source-date") VerifyAcgSourceDate(settings, output);
        if (feature == "acg-source-date") { settings.Close(); return; }
        if (feature is null or "punctuation")
        {
            await VerifyPunctuationPage(settings, output);
            await VerifyWindowsSymbolWidth(settings);
        }
        if (feature == "punctuation") { settings.Close(); return; }
        if (feature is null or "disabled-settings") await VerifyDisabledSettings(settings, output);
        if (feature == "disabled-settings") { settings.Close(); return; }
        if (feature is null or "zhuyin-mode") await VerifyZhuyinMode(settings, output);
        if (feature == "zhuyin-mode") { settings.Close(); return; }
        if (feature is null or "mixed-english-writing") await VerifyMixedEnglishWriting(settings, output);
        if (feature == "mixed-english-writing") { settings.Close(); return; }
        var oneSymbolToggle = (Controls.SettingToggle)settings.FindName("FuzzyOneSymToggle");
        foreach (bool windows in new[] { true, false })
        {
            settings.LoadProfile(windows);
            if (settings.Vm.FuzzyOneSym) throw new InvalidDataException("One-symbol tolerance must default off");
            oneSymbolToggle.SetToggleForVerification(true);
            settings.Vm.Save(); settings.Vm.Load();
            if (!settings.Vm.FuzzyOneSym || !oneSymbolToggle.IsOn)
                throw new InvalidDataException("One-symbol tolerance did not survive save and reload");
            settings.Vm.Keyboard = 3; await Task.Delay(60);
            if (oneSymbolToggle.IsEnabled || !settings.Vm.FuzzyOneSym)
                throw new InvalidDataException("Pinyin must disable one-symbol tolerance while retaining its value");
            settings.Vm.Keyboard = 0; await Task.Delay(60);
            if (!oneSymbolToggle.IsEnabled) throw new InvalidDataException("Zhuyin must restore one-symbol tolerance");
            oneSymbolToggle.SetToggleForVerification(false);
            settings.Vm.Save();
        }
        var abbreviationToggle = (Controls.SettingToggle)settings.FindName("AbbreviationToggle");
        var mixedSelector = (ComboBox)settings.FindName("MixedModeSelector");
        foreach (bool windows in new[] { true, false })
        {
            settings.LoadProfile(windows);
            if (settings.Vm.Abbreviation) throw new InvalidDataException("Abbreviation must default off");
            settings.Vm.MixedMode = 1;
            abbreviationToggle.SetToggleForVerification(true);
            settings.Vm.Save(); settings.Vm.Load(); await Task.Delay(80);
            if (!settings.Vm.Abbreviation || mixedSelector.IsEnabled || settings.Vm.MixedMode != 1)
                throw new InvalidDataException("Abbreviation must retain the raw-mixing choice and disable its selector");
            if (!settings.Vm.PredictionShown || settings.Vm.CanChoosePrediction)
                throw new InvalidDataException("Abbreviation must show its effective prediction row");
            string abbreviationPreset = settings.Vm.ExportPreset("縮寫輸入");
            if (!abbreviationPreset.Contains("abbreviation=1"))
                throw new InvalidDataException("Abbreviation was lost from the shared preset");
            settings.Vm.Keyboard = 3; await Task.Delay(60);
            if (abbreviationToggle.IsEnabled || settings.Vm.AbbreviationEnabled || !settings.Vm.Abbreviation)
                throw new InvalidDataException("Pinyin must retain and deactivate abbreviation");
            settings.Vm.Keyboard = 0;
            abbreviationToggle.SetToggleForVerification(false); await Task.Delay(60);
            if (!mixedSelector.IsEnabled || settings.Vm.MixedMode != 1)
                throw new InvalidDataException("Disabling abbreviation must restore the selected mixing mode");
            settings.Vm.Save();
        }
        string legacy = "[profile]\nschema=2\ninteraction=windows\n[engine]\nmodel=2\nranking=formal\n[input]\nlearning=1\nassociations=0\nescape_clears=0\n[appearance]\nfont_size=22\n";
        File.WriteAllText(Models.ProfileStore.Path, legacy); settings.Vm.Load();
        if (settings.Vm.EnglishOverwrite) throw new InvalidDataException("A missing English overwrite setting must display off");
        if (settings.Vm.Model != 5 || !settings.Vm.Learning || settings.Vm.Associations || settings.Vm.Prediction || File.ReadAllText(Models.ProfileStore.Path) != legacy)
            throw new InvalidDataException("Read-only schema 2 migration did not preserve settings or original file");
        settings.Vm.Save();
        if (File.ReadAllText(Models.ProfileStore.Path + ".schema2.bak") != legacy)
            throw new InvalidDataException("Explicit save did not retain the legacy profile backup");
        settings.Vm.Preset(true); settings.Vm.Save(); settings.Vm.Load();
        if (settings.Vm.Interaction != 0 || !settings.Vm.ShiftToggle || settings.Vm.CtrlSpaceToggle || settings.Vm.Model != 5 || !settings.Vm.Learning || settings.Vm.FontSize != 22 || settings.Vm.Associations || settings.Vm.Prediction)
            throw new InvalidDataException("Windows preset/retained data round-trip failed");
        settings.Vm.Preset(false); settings.Vm.Save(); settings.Vm.Load();
        if (settings.Vm.Interaction != 1 || !settings.Vm.ShiftToggle || !settings.Vm.Learning) throw new InvalidDataException("Shanjie profile round-trip failed");
        foreach (bool overwrite in new[] { true, false }) {
            settings.Vm.EnglishOverwrite = overwrite; settings.Vm.Preset(true); settings.Vm.Save(); settings.Vm.Load();
            if (settings.Vm.EnglishOverwrite != overwrite || Models.ProfileDocument.Parse(File.ReadAllText(Models.ProfileStore.Path)).Flag("input", "english_overwrite", !overwrite) != overwrite)
                throw new InvalidDataException("The preset and saved profile must keep the English overwrite choice");
        }
        settings.LoadProfile(true);
        settings.Vm.Save(); settings.Vm.Load(); if (settings.Vm.Model != 5 || settings.Vm.CandidateLayout != 0) throw new InvalidDataException("Latest model/Windows template failed");
        var candidateLayout = (Controls.Segmented)settings.FindName("CandidateLayoutChoice");
        foreach (int choice in new[] { 1, 0 }) {
            candidateLayout.SelectedIndex = choice;
            if (settings.Vm.CandidateLayout != choice) throw new InvalidDataException("Candidate layout binding failed");
            settings.Vm.Save(); settings.Vm.Load();
            string expectedLayout = choice == 0 ? "vertical" : "horizontal";
            if (settings.Vm.CandidateLayout != choice || !File.ReadAllText(Models.ProfileStore.Path).Contains("layout=" + expectedLayout))
                throw new InvalidDataException("Candidate layout round-trip failed");
        }
        foreach (var pack in new[] { (Name: "BeautyPackToggle", Key: "beauty_pack"), (Name: "MemePackToggle", Key: "meme_pack") }) {
            var toggle = (Controls.SettingToggle)settings.FindName(pack.Name);
            bool enabled = pack.Key == "beauty_pack" ? settings.Vm.BeautyPack : settings.Vm.MemePack;
            if (!enabled) throw new InvalidDataException(pack.Key + " must default on");
            byte[] before = File.ReadAllBytes(Models.ProfileStore.Path);
            toggle.SetToggleForVerification(false);
            if (!settings.Vm.HasChanges || !File.ReadAllBytes(Models.ProfileStore.Path).SequenceEqual(before))
                throw new InvalidDataException(pack.Key + " must remain an unsaved draft");
            settings.Vm.Save(); settings.Vm.Load();
            settings.Vm.Preset(false);settings.Vm.Save();settings.Vm.Load();
            if (Models.ProfileStore.Load().Flag("engine", pack.Key, true))
                throw new InvalidDataException(pack.Key + " opt-out was replaced by an operation preset");
            toggle.SetToggleForVerification(true);settings.Vm.Save();settings.Vm.Load();
        }
        {
            var toggle = (Controls.SettingToggle)settings.FindName("Tone3SandhiToggle");
            if (!settings.Vm.Tone3Sandhi) throw new InvalidDataException("tone3_sandhi must default on");
            byte[] before = File.ReadAllBytes(Models.ProfileStore.Path);
            toggle.SetToggleForVerification(false);
            if (!settings.Vm.HasChanges || !File.ReadAllBytes(Models.ProfileStore.Path).SequenceEqual(before))
                throw new InvalidDataException("tone3_sandhi must remain an unsaved draft");
            settings.Vm.Save(); settings.Vm.Load();
            settings.Vm.Preset(false); settings.Vm.Save(); settings.Vm.Load();
            if (Models.ProfileStore.Load().Flag("engine", "tone3_sandhi", true))
                throw new InvalidDataException("tone3_sandhi opt-out was replaced by an operation preset");
            toggle.SetToggleForVerification(true); settings.Vm.Save(); settings.Vm.Load();
        }
        {
            var toggle = (Controls.SettingToggle)settings.FindName("EnglishHintToggle");
            if (!settings.Vm.EnglishHint) throw new InvalidDataException("english_hint must default on");
            byte[] before = File.ReadAllBytes(Models.ProfileStore.Path);
            toggle.SetToggleForVerification(false);
            if (!settings.Vm.HasChanges || !File.ReadAllBytes(Models.ProfileStore.Path).SequenceEqual(before))
                throw new InvalidDataException("english_hint must remain an unsaved draft");
            settings.Vm.Save(); settings.Vm.Load();
            if (settings.Vm.EnglishHint || Models.ProfileStore.Load().Flag("candidates", "english_hint", true))
                throw new InvalidDataException("english_hint opt-out failed to persist");
            if (!settings.Vm.Tone3Sandhi) throw new InvalidDataException("english_hint toggle unexpectedly changed tone3_sandhi");
            toggle.SetToggleForVerification(true); settings.Vm.Save(); settings.Vm.Load();
        }
        foreach (int variant in Enumerable.Range(0,settings.Vm.AvailableModels.Count).Reverse()) {
            settings.SetModelForVerification(variant); await Task.Delay(60);
            if(settings.Vm.ModelVariant!=variant) throw new InvalidDataException("Model selector binding failed");
            settings.Vm.Save(); settings.Vm.Load();
            if(settings.Vm.ModelVariant!=variant || settings.Vm.ModelId!=settings.Vm.AvailableModels[variant].Id) throw new InvalidDataException("Model variant persistence failed");
            settings.Vm.Preset(true);
            if(settings.Vm.ModelVariant!=variant) throw new InvalidDataException("Operation preset replaced personal model choice");
        }
        await VerifyModelRescans(settings); VerifyCatalogText(); await VerifyAboutModels(settings, output);
        // Palette preview, invalid HEX rejection, personal choices surviving a preset, and persistence.
        settings.Vm.AccentMode=2;settings.Vm.AccentColor="#FFFF00";settings.Vm.PureBlack=true;settings.Vm.Theme=2;settings.Vm.AnimationMode=1;
        settings.Vm.Save();settings.Vm.Load();
        if (settings.Vm.AccentMode!=2 || settings.Vm.AccentColor!="#FFFF00" || !settings.Vm.PureBlack || settings.Vm.AnimationMode!=1 || !Controls.Motion.Animated)
            throw new InvalidDataException("Appearance save/reload failed");
        if (!Controls.Motion.HighContrast && (Controls.Motion.Accent.Color.R!=255 || Controls.Motion.Accent.Color.G!=255 || Controls.Motion.OnAccent.Color.R!=0))
            throw new InvalidDataException("Bright accent selection is unreadable or not applied");
        byte[] validAppearance=File.ReadAllBytes(Models.ProfileStore.Path);settings.Vm.AccentColor="#zzzzzz";
        bool rejectedHex=false;try{settings.Vm.Save();}catch(InvalidDataException){rejectedHex=true;}
        if(!rejectedHex || !File.ReadAllBytes(Models.ProfileStore.Path).SequenceEqual(validAppearance))throw new InvalidDataException("Invalid HEX changed saved settings");
        settings.Vm.AccentColor="#FFFF00";settings.Vm.Preset(true);
        if(settings.Vm.AccentMode!=2 || !settings.Vm.PureBlack || settings.Vm.AnimationMode!=1)throw new InvalidDataException("Preset replaced personal appearance");
        settings.ShowAppearance();await Task.Delay(150);settings.CaptureElement.UpdateLayout();
        foreach(bool systemMotion in new[]{false,true}) {
            Controls.Motion.SystemAnimationsForVerification=systemMotion;
            foreach(int mode in new[]{0,1,2}) {
                settings.Vm.AnimationMode=mode;
                if(Controls.Motion.Animated!=(mode==1 || mode==0 && systemMotion))throw new InvalidDataException("Animation policy ignored");
            }
        }
        Controls.Motion.SystemAnimationsForVerification=null;
        settings.Vm.AccentMode=1;settings.Vm.AnimationMode=0;settings.Vm.PureBlack=false;
        await Task.Delay(150);settings.CaptureElement.UpdateLayout();
        settings.Vm.AccentMode=0;settings.Vm.AccentColor="#5874C9";settings.Vm.Save();
        // 0.6.0: per-key punctuation and a shared preset round-trip that keeps personal data.
        settings.Vm.PunctuationLayout = 1;
        settings.Vm.Save(); settings.Vm.Load();
        if (settings.Vm.PunctuationLayout != 1) throw new InvalidDataException("McBopomofo punctuation setting did not survive reload");
        settings.Vm.ResetHalfPunctuation();
        if (settings.Vm.HalfPunct || !settings.Vm.HalfPunctKeys[2].IsOn || settings.Vm.HalfPunctKeys[9].IsOn)
            throw new InvalidDataException("Half-width punctuation defaults differ");
        settings.Vm.HalfPunct = true;
        settings.Vm.HalfPunctKeys[9].IsOn = true;
        settings.Vm.HalfPunctKeys[2].IsOn = false;
        settings.Vm.Save(); settings.Vm.Load();
        if (!settings.Vm.HalfPunct || !settings.Vm.HalfPunctKeys[9].IsOn || settings.Vm.HalfPunctKeys[2].IsOn)
            throw new InvalidDataException("Half-width punctuation did not survive reload");
        settings.Vm.HalfPunct = false;
        settings.Vm.Save(); settings.Vm.Load();
        if (settings.Vm.HalfPunct || !settings.Vm.HalfPunctKeys[9].IsOn || settings.Vm.HalfPunctKeys[2].IsOn)
            throw new InvalidDataException("Disabling half-width punctuation lost the key choices");
        settings.Vm.HalfPunct = true;
        string shared = settings.Vm.ExportPreset("驗證預設");
        if (shared.Contains("font_size") || shared.Contains("dictionary")) throw new InvalidDataException("Exported preset carries personal data");
        settings.LoadProfile(true); settings.Vm.ImportPreset(shared, "fallback"); settings.RefreshPresets();
        if (settings.Vm.PunctuationLayout != 1 || settings.Vm.FontSize != 22 || !File.Exists(Path.Combine(ViewModels.SettingsViewModel.PresetFolder, "驗證預設.ini")))
            throw new InvalidDataException("Shared preset import failed");
        if (!settings.Vm.HalfPunct || !settings.Vm.HalfPunctKeys[9].IsOn || settings.Vm.HalfPunctKeys[2].IsOn)
            throw new InvalidDataException("Shared preset lost half-width punctuation");
        bool rejected = false;
        try { settings.Vm.ImportPreset("[candidates]\nenter_to_cursor=2\n", "bad"); } catch (InvalidDataException) { rejected = true; }
        if (!rejected) throw new InvalidDataException("Invalid preset was accepted");
        settings.LoadProfile(true); settings.Vm.Save(); settings.Vm.Load(); ShuangpinVerifier.RemoveCustom(settings.Vm);
        settings.ShowSection(MainWindow.Pages.Dictionary); settings.SetPredictionForVerification(true); await Task.Delay(60);
        if (!settings.Vm.Prediction) throw new InvalidDataException("Native toggle did not update the shared draft");
        settings.SetPredictionForVerification(false); await Task.Delay(60);
        if (settings.Vm.Prediction) throw new InvalidDataException("Native toggle off did not update the shared draft");
        settings.ShowSection(MainWindow.Pages.English); settings.SetCapsLockForVerification(false); await Task.Delay(60);
        if (settings.Vm.CapsLockEnglish) throw new InvalidDataException("Caps Lock toggle off did not update the shared draft");
        settings.SetCapsLockForVerification(true); await Task.Delay(60);
        if (!settings.Vm.CapsLockEnglish) throw new InvalidDataException("Caps Lock toggle on did not update the shared draft");
        // A saved opt-out stays: saving must not run the older-schema migration again.
        bool backquote = settings.Vm.BackquoteSymbols;
        settings.Vm.BackquoteSymbols = false; settings.Vm.Save(); settings.Vm.Load();
        if (settings.Vm.BackquoteSymbols) throw new InvalidDataException("Saving reset an explicit backquote opt-out");
        settings.Vm.BackquoteSymbols = backquote; settings.Vm.Save(); settings.Vm.Load();
        // One choice: off, raw-key mixing, upstream English; 兩者並用 is gone.
        if (settings.MixedModeCountForVerification != 3) throw new InvalidDataException("The mixing mode should offer exactly off, raw-key mixing and upstream English");
        foreach (var mode in new[] { 1, 2, 0 })
        {
            settings.SetMixedModeForVerification(mode); await Task.Delay(60);
            if (settings.Vm.MixedMode != mode) throw new InvalidDataException($"Mixed mode {mode} binding failed");
            settings.Vm.Save(); settings.Vm.Load();
            if (settings.Vm.MixedMode != mode) throw new InvalidDataException($"Mixed mode {mode} persistence failed");
            bool forced = mode == 1;
            if (settings.Vm.ReadingPanelShown != forced || settings.Vm.CanChooseReadingPanel == forced || settings.Vm.ReadingPanel) throw new InvalidDataException($"Mixed mode {mode} reading panel rule failed");
        }
        foreach (bool enabled in new[] { true, false }) {
            settings.SetSpaceInputsZhuyinForVerification(enabled); await Task.Delay(60);
            if (settings.Vm.SpaceInputsZhuyin != enabled) throw new InvalidDataException("Space Zhuyin toggle binding failed");
            settings.Vm.Save(); settings.Vm.Load();
            if (settings.Vm.SpaceInputsZhuyin != enabled) throw new InvalidDataException("Space Zhuyin toggle persistence failed");
        }
        DictionaryVerifier.SaveBothKinds(settings.Vm); settings.Vm.Ranking = 0; settings.Vm.Learning = false; settings.Vm.FontSize = 18; settings.Vm.DictionaryText = "";
        settings.LoadProfile(true); settings.SaveDraft();
        foreach (int theme in new[] { 1, 2 })
        {
            settings.Vm.Theme = theme;
            for (int page = 0; page < MainWindow.Pages.Count; page++)
            {
                settings.ShowSection(page); await Task.Delay(350);
                settings.CaptureElement.UpdateLayout();
            }
            settings.ShowSection(0); settings.SaveDraft(); await Task.Delay(350);
            settings.CaptureElement.UpdateLayout();
            // The status bar in each severity; the app has no warning message yet, so that one is sample text.
            foreach (var (severity, name, text) in new[] {
                (Microsoft.UI.Xaml.Controls.InfoBarSeverity.Success, "success", "快速設定已套用。"),
                (Microsoft.UI.Xaml.Controls.InfoBarSeverity.Informational, "info", "已載入「微軟注音按鍵」操作預設，按儲存後才套用。"),
                (Microsoft.UI.Xaml.Controls.InfoBarSeverity.Warning, "warning", "驗證用的警告訊息：這一行測試換行時圖示、文字與關閉按鈕的對齊，所以刻意寫得比較長一些，好讓它在設定視窗裡折成兩行。"),
                (Microsoft.UI.Xaml.Controls.InfoBarSeverity.Error, "error", "無法儲存設定：存取被拒。") })
            {
                settings.ShowFeedbackForVerification(severity, text); await Task.Delay(350);
                settings.CaptureElement.UpdateLayout();
            }
            settings.ShowSection(MainWindow.Pages.Dictionary); settings.Vm.DictionaryText = "ㄋㄧˇ 你好"; settings.SaveDraft(); await Task.Delay(350);
            settings.CaptureElement.UpdateLayout();
            settings.Vm.DictionaryText = ""; settings.LoadProfile(false); settings.ShowSection(MainWindow.Pages.Candidates); await Task.Delay(350);
            settings.CaptureElement.UpdateLayout();
            settings.LoadProfile(true); await Task.Delay(350);
            settings.CaptureElement.UpdateLayout();
            settings.Vm.Theme = theme; settings.ShowModelOptions(); await Task.Delay(350);
            settings.CaptureElement.UpdateLayout();
            settings.ShowCandidateKeys(); await Task.Delay(350); settings.CaptureElement.UpdateLayout();
            settings.ShowSpaceOptions(); await Task.Delay(350); settings.CaptureElement.UpdateLayout();
            settings.ShowAppearance(); await Task.Delay(350); settings.CaptureElement.UpdateLayout();
            settings.ShowDictionary(); await Task.Delay(350); settings.CaptureElement.UpdateLayout();
        }
        settings.Close();
    }
}
