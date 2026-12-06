using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Shapes;
using Shanjie_UI.Models;
using Windows.UI.ViewManagement;
namespace Shanjie_UI.Controls;

/// <summary>A row of bundled contributor portraits; the page makes no network request.</summary>
public sealed partial class ContributorsView : UserControl
{
    internal readonly List<Ellipse> Faces = [];
    internal Glass.GlassWindow? GlassHost { private get; set; }
    Action? refreshOpenCard;
    internal void RefreshGlass() => refreshOpenCard?.Invoke();

    public ContributorsView()
    {
        var faces = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        foreach (var person in Contributors.Catalog.Contributors)
        {
            var portrait = new ImageBrush { ImageSource = new BitmapImage(person.Portrait) { DecodePixelWidth = 96 }, Stretch = Stretch.UniformToFill };
            var face = new Ellipse { Width = 32, Height = 32, Fill = portrait };
            var link = new HyperlinkButton
            {
                Content = face, Padding = new Thickness(0), MinWidth = 0, MinHeight = 0, CornerRadius = new CornerRadius(16),
                NavigateUri = person.Profile
            };
            AutomationProperties.SetName(link, person.Name);

            var avatar = new Ellipse { Width = 40, Height = 40, Fill = portrait, StrokeThickness = 1 };
            var details = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
            details.Children.Add(avatar);
            details.Children.Add(new TextBlock { Text = person.Name, FontSize = 14, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
                VerticalAlignment = VerticalAlignment.Center, MaxWidth = 200, TextTrimming = TextTrimming.CharacterEllipsis });
            var tip = new ToolTip
            {
                Content = details, Placement = PlacementMode.Bottom,
                Style = (Style)Application.Current.Resources["SjContributorToolTip"]
            };
            void ApplyGlass()
            {
                var theme = face.ActualTheme;
                tip.RequestedTheme = theme;
                var host = GlassHost;
                bool dark = theme == ElementTheme.Dark;
                bool highContrast = Motion.HighContrast;
                avatar.Stroke = new SolidColorBrush(AppearanceController.ColorOf(dark ? 0xFFFFFFu : 0x000000u)) { Opacity = 0.14 };
                bool pureBlack = dark && host?.PureBlack == true;
                uint solidColor = dark ? 0x161619u : 0xF9F9FAu;
                if (pureBlack) solidColor = 0;
                else if (host?.SolidFallback == true) solidColor = dark ? 0x202020u : 0xF3F3F3u;
                var fallback = highContrast ? new UISettings().UIElementColor(UIElementType.Window)
                    : AppearanceController.ColorOf(solidColor);
                tip.Background = !highContrast && !pureBlack && host is { CanShowGlass: true }
                    ? new AcrylicBrush
                    {
                        TintColor = AppearanceController.ColorOf(dark ? 0x1C1C20u : 0xF6F6F8u),
                        // Use the same density floor and luminosity as the settings window.
                        TintOpacity = 0.68 + 0.32 * host.Tint,
                        TintLuminosityOpacity = 0.38,
                        FallbackColor = fallback
                    }
                    : new SolidColorBrush(fallback);
            }
            tip.Opened += (_, _) => { refreshOpenCard = ApplyGlass; ApplyGlass(); };
            tip.Closed += (_, _) =>
            {
                if (refreshOpenCard == ApplyGlass) refreshOpenCard = null;
            };
            face.ActualThemeChanged += (owner, _) =>
            {
                tip.RequestedTheme = owner.ActualTheme;
                if (tip.IsOpen) ApplyGlass();
            };
            ToolTipService.SetToolTip(link, tip);
            Faces.Add(face);
            faces.Children.Add(link);
        }
        Content = faces;
    }
}
