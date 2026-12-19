using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Shapes;
namespace Shanjie_UI.Controls;

/// <summary>The app mark over a soft radial accent glow; high contrast keeps only the mark.</summary>
public sealed partial class HeroLogo : UserControl
{
    public static readonly DependencyProperty LogoSizeProperty = DependencyProperty.Register(
        nameof(LogoSize), typeof(double), typeof(HeroLogo), new PropertyMetadata(72.0, (d, _) => ((HeroLogo)d).ApplySize()));

    public double LogoSize
    {
        get => (double)GetValue(LogoSizeProperty);
        set => SetValue(LogoSizeProperty, value);
    }

    private readonly Grid host;
    private readonly Ellipse? glow;
    internal Image LogoImage { get; }

    public HeroLogo()
    {
        IsTabStop = false;
        HorizontalAlignment = HorizontalAlignment.Center;
        VerticalAlignment = VerticalAlignment.Center;
        host = new Grid { HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        if (!Motion.HighContrast)
        {
            glow = new Ellipse { Fill = GlowBrush() };
            host.Children.Add(glow);
        }
        LogoImage = new Image
        {
            Source = new BitmapImage(new Uri("ms-appx:///Assets/Square150x150Logo.scale-200.png")),
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetAccessibilityView(LogoImage, AccessibilityView.Raw);
        host.Children.Add(LogoImage);
        Content = host;
        ApplySize();
    }

    private void ApplySize()
    {
        double size = LogoSize;
        LogoImage.Width = size;
        LogoImage.Height = size;
        double scale = size / 72.0;
        host.Width = 168 * scale;
        host.Height = 112 * scale;
        if (glow is not null)
        {
            glow.Width = host.Width;
            glow.Height = host.Height;
        }
    }

    private static Brush GlowBrush()
    {
        var accent = Motion.AccentColor;
        var brush = new RadialGradientBrush();
        brush.GradientStops.Add(new GradientStop { Offset = 0, Color = Motion.WithAlpha(accent, 0.30) });
        brush.GradientStops.Add(new GradientStop { Offset = 0.6, Color = Motion.WithAlpha(accent, 0.08) });
        brush.GradientStops.Add(new GradientStop { Offset = 1, Color = Motion.WithAlpha(accent, 0) });
        return brush;
    }
}
