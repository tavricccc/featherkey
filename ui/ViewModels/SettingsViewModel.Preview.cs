using Shanjie_UI.Models;
namespace Shanjie_UI.ViewModels;

public sealed partial class SettingsViewModel
{
    /// The window shows another profile's look without it becoming an unsaved change; the saved profile's takes it back.
    internal void PreviewAppearance(ProfileDocument document)
    {
        bool previous = loading; loading = true;
        try { ReadAppearance(document); }
        finally { loading = previous; }
    }
    void ReadAppearance(ProfileDocument document)
    {
        Theme = document.Number("appearance", "theme", 0); FontSize = document.Number("appearance", "font_size", 16); FontChoice = FontIndex(document.Read("appearance", "font_family", ""));
        ModeIndicator = document.Flag("appearance", "mode_indicator", true); GlassTint = Math.Clamp(document.Number("appearance", "glass_tint", 42), 0, 100);
        AccentMode = Math.Max(0, Array.IndexOf(new[] { "default", "windows", "custom" }, document.Read("appearance", "accent", "default")));
        AccentColor = document.Read("appearance", "accent_color", "#5874C9"); PureBlack = document.Flag("appearance", "pure_black", false);
        AnimationMode = Math.Max(0, Array.IndexOf(new[] { "system", "on", "off" }, document.Read("appearance", "animation", "system")));
    }
}
