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

/// Model selection, the download catalog and the About page.
internal static partial class VisualVerifier
{
    /// A rescan after download rebuilds the list; the selector must still show the draft model, without prompting or saving.
    private static async Task VerifyModelRescans(MainWindow settings)
    {
        var installed = settings.Vm.AvailableModels.ToList();
        Models.ModelChoice a = new("fixture-a", "測試配套 A（已下載）"), b = new("fixture-b", "測試配套 B（已下載）");
        b = b with { InstalledSpec = Models.ModelCatalog.Known()[0] };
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
        settings.ShowSection(MainWindow.Pages.Models); await Expect(b.Id, "Rescan while another category is shown");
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
}
