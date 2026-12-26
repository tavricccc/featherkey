using Shanjie_UI.Models;

namespace Shanjie_UI.Setup;

/// <summary>
/// 升級後在右下角完成卡提供即時開關的重點新功能。只在跨過 <see cref="IntroducedIn"/> 的升級顯示一次，避免無關的小改動打擾使用者。
/// </summary>
internal sealed record UpgradeFeature(
    string IntroducedIn,
    string Title,
    string Description,
    string Section,
    string Key,
    bool DefaultValue);

internal static class UpgradeFeatures
{
    /// <summary>
    /// 依版本宣告的新功能清單。使用引入該功能的開發版或正式版號：例如 1.2.0-Nightly.15 同時涵蓋「1.1.0 → 1.2.0-Nightly.15+」與「1.1.0 → 1.2.0」。
    /// </summary>
    internal static readonly IReadOnlyList<UpgradeFeature> Catalog =
    [
        new("1.2.0-Nightly.15", "原鍵混打 Email 補全", "輸入信箱時自動提示常用網域", "input", "email_mixed", false),
        new("1.2.0-Nightly.15", "英文模式 Email 補全", "英文模式下也補全已記住的信箱", "input", "email_english", false),
    ];

    internal static IReadOnlyList<UpgradeFeature> Between(string? installed, string package, IReadOnlyList<UpgradeFeature>? catalog = null)
    {
        if (string.IsNullOrWhiteSpace(installed) || string.IsNullOrWhiteSpace(package)) return [];
        if (!Version.TryParse(installed.Split('-')[0], out _) || !Version.TryParse(package.Split('-')[0], out _)) return [];
        return (catalog ?? Catalog)
            .Where(f => UpdateService.Compare(f.IntroducedIn, installed) > 0 && UpdateService.Compare(f.IntroducedIn, package) <= 0)
            .ToArray();
    }

    internal static bool Read(UpgradeFeature feature)
    {
        try { return ProfileStore.Load().Flag(feature.Section, feature.Key, feature.DefaultValue); }
        catch (Exception) { return feature.DefaultValue; }
    }

    internal static void Apply(UpgradeFeature feature, bool enabled)
    {
        try
        {
            if (QuickSetupGate.Elevated()) Interop.Native.sj_prepare_data_folder();
            var document = ProfileStore.Load();
            document.Set(feature.Section, feature.Key, enabled);
            ProfileStore.Save(document.ToString());
        }
        catch (Exception error)
        {
            StartupDiagnostics.Write(error, "upgrade-feature-apply");
        }
    }
}
