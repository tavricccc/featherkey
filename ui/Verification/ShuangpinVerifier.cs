using Shanjie_UI.ViewModels;

namespace Shanjie_UI.Verification;

internal static class ShuangpinVerifier
{
    /// Removing the imported scheme takes effect on save, and a save that fails keeps the file.
    public static void RemoveCustom(SettingsViewModel page)
    {
        File.WriteAllText(SettingsViewModel.CustomShuangpinPath, "public fixture scheme");
        page.ShuangpinScheme = 2; page.Save(); page.Load();
        page.ClearCustomShuangpin();
        if (!File.Exists(SettingsViewModel.CustomShuangpinPath) || page.HasCustomShuangpin || page.ShuangpinScheme != 0) throw new InvalidDataException("Removing a scheme must wait for the save");
        string words = page.DictionaryText; page.DictionaryText = "ㄋㄧˇ 你好";
        bool rejected = false; try { page.Save(); } catch (InvalidDataException) { rejected = true; }
        if (!rejected || !File.Exists(SettingsViewModel.CustomShuangpinPath)) throw new InvalidDataException("A failed save deleted the custom scheme");
        page.DictionaryText = words; page.Save();
        if (File.Exists(SettingsViewModel.CustomShuangpinPath) || page.HasCustomShuangpin) throw new InvalidDataException("The custom scheme was not removed on save");
    }
}
