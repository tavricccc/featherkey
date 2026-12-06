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
            var name = person.Role.Length > 0 ? $"{person.Name}（{person.Role}）" : person.Name;
            AutomationProperties.SetName(face, name);

            var identity = new Grid { ColumnSpacing = 12 };
            identity.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            identity.ColumnDefinitions.Add(new ColumnDefinition());
            var avatar = new Ellipse { Width = 56, Height = 56, Fill = portrait, StrokeThickness = 1 };
            identity.Children.Add(avatar);
            var caption = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
            caption.Children.Add(new TextBlock { Text = person.Name, FontSize = 15, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, TextWrapping = TextWrapping.Wrap });
            caption.Children.Add(new TextBlock { Text = $"@{person.Login}", FontSize = 12, Opacity = 0.68, TextWrapping = TextWrapping.Wrap });
            var badge = person.Role.Length == 0 ? null : new Border
            {
                Margin = new Thickness(0, 4, 0, 0), Padding = new Thickness(8, 1, 8, 2), CornerRadius = new CornerRadius(9),
                HorizontalAlignment = HorizontalAlignment.Left,
                Child = new TextBlock { Text = person.Role, FontSize = 11, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold }
            };
            if (badge != null) caption.Children.Add(badge);
            Grid.SetColumn(caption, 1);
            identity.Children.Add(caption);

            var details = new StackPanel { MinWidth = 200, MaxWidth = 280 };
            details.Children.Add(identity);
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
                if (badge != null)
                    badge.Background = highContrast ? null : new SolidColorBrush(Motion.Accent.Color) { Opacity = dark ? 0.32 : 0.16 };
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
            ToolTipService.SetToolTip(face, tip);
            Faces.Add(face);
            faces.Children.Add(face);
        }
        Content = faces;
    }
}
