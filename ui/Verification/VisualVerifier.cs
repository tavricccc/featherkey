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
internal static partial class VisualVerifier
{
    private static async Task VerifyZhuyinMode(MainWindow settings, string output)
    {
        var selector = (Controls.Segmented)settings.FindName("OutputModeSelector");
        foreach (bool windows in new[] { true, false })
        {
            settings.LoadProfile(windows);
            settings.Vm.Save(); settings.Vm.Load();
            settings.ShowSection(MainWindow.Pages.English); await Task.Delay(100);
            if (selector.SelectedIndex != 0 || settings.Vm.ZhuyinOnly) throw new InvalidDataException("Text output did not default to the normal mode");
            var saved = File.ReadAllBytes(Models.ProfileStore.Path);
            if (!selector.TrySelect(1)) throw new InvalidDataException("Pure Zhuyin cannot be selected");
            await Task.Delay(60);
            if (!settings.Vm.ZhuyinOnly || !settings.Vm.HasChanges || !File.ReadAllBytes(Models.ProfileStore.Path).SequenceEqual(saved))
                throw new InvalidDataException("Pure Zhuyin choice did not remain an unsaved draft");
            settings.Vm.Save(); settings.Vm.Load(); await Task.Delay(60);
            if (!settings.Vm.ZhuyinOnly) throw new InvalidDataException("Reload lost the pure Zhuyin preference");
            if (!settings.Vm.ExportPreset("純注音").Contains("zhuyin_only=1")) throw new InvalidDataException("Shared preset lost pure Zhuyin");
            if (windows) foreach (int theme in new[] { 1, 2 })
            {
                settings.Vm.Theme = theme; await Task.Delay(100);
                settings.CaptureElement.UpdateLayout();
            }

            if (!selector.TrySelect(2)) throw new InvalidDataException("Could not select simplified output");
            settings.Vm.Save(); settings.Vm.Load(); await Task.Delay(60);
            var profile = Models.ProfileStore.Load();
            if (selector.SelectedIndex != 2 || profile.Flag("input", "zhuyin_only", true) || !profile.Flag("input", "simplified_output", false))
                throw new InvalidDataException("Simplified output did not save as the only selected mode");

            // Older test builds could save both output flags; Zhuyin wins on load and saving clears the other.
            profile.Set("input", "zhuyin_only", true);
            profile.Set("input", "simplified_output", true);
            Models.ProfileStore.Save(profile.ToString());
            settings.Vm.Load(); await Task.Delay(60);
            if (selector.SelectedIndex != 1) throw new InvalidDataException("Conflicting old output settings loaded the wrong mode");
            settings.Vm.Save();
            var resolved = Models.ProfileStore.Load();
            if (!resolved.Flag("input", "zhuyin_only", false) || resolved.Flag("input", "simplified_output", true))
                throw new InvalidDataException("Saving retained both old output flags");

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
            settings.Vm.Save(); settings.Vm.Load();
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
            settings.Vm.Save(); settings.Vm.Load(); await Task.Delay(60);
            if (settings.Vm.MixedEnglishWriting || toggle.IsOn || Models.ProfileStore.Load().Flag("input", "mixed_english_writing", true))
                throw new InvalidDataException("Reload lost raw-key mixing official writing opt-out preference");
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
    private static IEnumerable<DependencyObject> Descendants(DependencyObject root)
    {
        for (int i = 0; i < Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChildrenCount(root); i++)
        {
            var child = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChild(root, i);
            yield return child;
            foreach (var descendant in Descendants(child)) yield return descendant;
        }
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
        settings.LoadProfile(true); settings.Vm.Save(); settings.Vm.Load();
        settings.ShowSection(MainWindow.Pages.Candidates); settings.SetPredictionForVerification(true); await Task.Delay(60);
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
                (Microsoft.UI.Xaml.Controls.InfoBarSeverity.Success, "success", "初始設定已套用。"),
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
