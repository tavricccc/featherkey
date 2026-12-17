using Microsoft.UI.Xaml;
using Shanjie_UI.Controls;
using Shanjie_UI.Models;
using Shanjie_UI.Setup;
namespace Shanjie_UI.Verification;

/// The answers about symbols, choosing words and the look: what they write, what they leave alone and what they preview.
internal static partial class QuickSetupVerifier
{
    const string Own = "[profile]\nschema=13\ninteraction=windows\n[engine]\nacg_pack=0\nfuzzy_zh_z=1\nfuzzy_adjacent=1\n[input]\nkeyboard=0\nzhuyin_only=1\nsimplified_output=0\n[punctuation]\nwindows_custom_punct=1\nwindows_full_punct_mask=4\nhalf_punct_mask=5\n[shortcuts]\nshift_toggle=1\nshift_side=2\n[appearance]\ntheme=2\naccent=custom\naccent_color=#123456\nfont_size=22\nglass_tint=70\n";

    static async Task VerifyChoices(MainWindow settings)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(ProfileStore.Path)!);
        VerifyOwnValues();
        VerifyWritten();
        await VerifyQuestions(settings);
        await VerifyPreview(settings);
        File.Delete(ProfileStore.Path); File.Delete(QuickSetupDraft.BackupPath); settings.Vm.Load();
    }
    /// "Keep mine" after another answer is as if nothing had been answered.
    static void VerifyOwnValues()
    {
        File.WriteAllText(ProfileStore.Path, Own);
        var draft = new QuickSetupDraft();
        Check(draft.OwnFuzzy && draft.OwnPacks && draft.OwnMarks && draft.StartsZhuyinOnly, "a person's own combinations should be offered to keep");
        draft.Fuzzy = FuzzyChoice.Both; draft.PackUse = PackChoice.None; draft.Output = OutputChoice.Simplified; draft.MarksFull = false;
        var d = draft.Current;
        Check(new[] { "fuzzy_en_eng", "fuzzy_zh_z", "fuzzy_ch_c", "fuzzy_sh_s", "fuzzy_adjacent" }.All(k => d.Flag("engine", k, false)) && !d.Flag("engine", "fuzzy_one_sym", false), "all sounds should set the four pairs and nothing else");
        Check(new[] { "acg_pack", "it_pack", "beauty_pack", "meme_pack", "quote_pack", "medical_pack", "legal_pack" }.All(k => !d.Flag("engine", k, true)), "closing the packs missed one");
        Check(!d.Flag("input", "zhuyin_only", true) && d.Flag("input", "simplified_output", false), "simplified output should replace Zhuyin only");
        Check(!d.Flag("punctuation", "windows_custom_punct", true) && d.Number("punctuation", "windows_full_punct_mask", 0) == 4, "half-width marks lost the ticked keys");
        draft.Fuzzy = FuzzyChoice.Own; draft.PackUse = PackChoice.Own; draft.Output = OutputChoice.Zhuyin; draft.MarksFull = true;
        Check(draft.Current.Number("punctuation", "windows_full_punct_mask", 0) == 4 && !draft.Changed, "going back to what it was should leave nothing changed");
        // A pinyin keyboard never runs Zhuyin-only output, so answering there leaves that choice for later.
        draft.Keyboard = 3; draft.Output = OutputChoice.Simplified;
        Check(draft.Current.Flag("input", "zhuyin_only", false) && draft.Output == OutputChoice.Simplified, "simplified output on pinyin touched the Zhuyin-only choice");
    }
    static void VerifyWritten()
    {
        File.Delete(ProfileStore.Path);
        var fresh = new QuickSetupDraft();
        Check(!fresh.MarksFull && !fresh.CjkSpacing && !fresh.Associations && !fresh.Horizontal && fresh.PackUse == PackChoice.All && fresh.Fuzzy == FuzzyChoice.None && fresh.Accent.Mode == "default" && fresh.FontSize == 16, "the Windows template's values");
        fresh.MarksFull = true; fresh.CjkSpacing = true; fresh.ShiftSide = 1; fresh.Horizontal = true; fresh.Associations = true; fresh.Theme = 1; fresh.Accent = ("custom", "#2E7D5B"); fresh.FontSize = 20; fresh.GlassTint = 100;
        Check(fresh.MarkIsFull(QuickSetupDraft.MarkExclamation) && fresh.MarkIsFull(QuickSetupDraft.MarkQuestion), "full-width marks");
        // Another template: what every template asks alike stays, what a template decides goes.
        fresh.Choose(QuickTemplate.Shanjie);
        Check(fresh.CjkSpacing && fresh.ShiftSide == 1 && fresh.Theme == 1 && fresh.Accent == ("custom", "#2E7D5B") && fresh.FontSize == 20 && fresh.GlassTint == 100, "another template dropped an answer it does not decide");
        Check(fresh.MarksFull && !fresh.Associations && !fresh.Current.Flag("punctuation", "windows_custom_punct", false), "another template kept an answer it decides");
        fresh.MarksFull = false;
        Check(!fresh.MarkIsFull(QuickSetupDraft.MarkExclamation) && fresh.MarkIsFull(QuickSetupDraft.MarkQuestion), "the upstream half-width marks");
        Check(fresh.Apply(), "the answers were not saved");
        var saved = ProfileStore.Load();
        Check(saved.Flag("input", "cjk_spacing", false) && saved.Number("shortcuts", "shift_side", 0) == 1 && saved.Flag("punctuation", "half_punct", false) && saved.Number("appearance", "theme", 0) == 1
            && saved.Read("appearance", "accent", "") == "custom" && saved.Read("appearance", "accent_color", "") == "#2E7D5B" && saved.Number("appearance", "font_size", 0) == 20 && saved.Number("appearance", "glass_tint", 0) == 100, "the saved answers");
        fresh.Accent = ("windows", "");
        Check(fresh.Apply() && ProfileStore.Load().Read("appearance", "accent", "") == "windows", "the Windows accent");
    }
    /// Which questions apply to which keyboard.
    static async Task VerifyQuestions(MainWindow settings)
    {
        File.WriteAllText(ProfileStore.Path, Own); settings.Vm.Load();
        settings.OpenQuickSetup(true); var view = settings.QuickSetup!; await Task.Delay(60);
        bool Asked(string key) => view.StepsForVerification.Contains(key);
        Check(Asked("shift-side") && Asked("punctuation") && !Asked("associations"), "Zhuyin-only output never lists associated words");
        foreach (string key in new[] { "simplified", "fuzzy", "packs", "accent", "font-size", "glass" })
            Check(view.QuestionForVerification(key).Shown.StartsWith("維持", StringComparison.Ordinal), key + " should start from keeping the person's own value");
        view.SelectForVerification("shift", 1);
        Check(!Asked("shift-side"), "a Shift that does not switch has no side to choose");
        Pick(view, "漢語拼音，加聲調");
        Check(!Asked("mix") && !Asked("punctuation") && Asked("fuzzy") && Asked("associations"), "the questions of toned pinyin");
        Pick(view, "漢語拼音，連著打");
        Check(!Asked("mix") && !Asked("punctuation") && !Asked("fuzzy") && !Asked("associations"), "the questions of continuous pinyin");
        Pick(view, "雙拼");
        Check(view.QuestionForVerification("mix").Options().Length == 2 && Asked("fuzzy") && !Asked("associations"), "the questions of Double Pinyin");
        view.SelectForVerification("mix", 1); Check(view.QuestionForVerification("mix").Read() == 1, "Double Pinyin should be able to leave English out");
        view.SkipForVerification(); await Closed(settings);
        Check(File.ReadAllText(ProfileStore.Path) == Own, "leaving the questions changed the file");
    }
    /// The window wears the answers while they are tried, and takes them off again without calling them unsaved changes.
    static async Task VerifyPreview(MainWindow settings)
    {
        var vm = settings.Vm; vm.Load();
        settings.OpenQuickSetup(true); var view = settings.QuickSetup!; await Task.Delay(60);
        view.ActivateForVerification("theme"); await Task.Delay(60);
        Check(view.PreviewShownForVerification && vm.Theme == 2 && view.ActualTheme == ElementTheme.Dark, "the look should start from the saved one");
        view.SelectForVerification("theme", 1); await Task.Delay(120);
        Check(vm.Theme == 1 && view.ActualTheme == ElementTheme.Light && Motion.Theme == ElementTheme.Light && view.StepForVerification == "theme" && view.PreviewShownForVerification, "the window did not take on the theme");
        view.ActivateForVerification("accent"); view.SelectForVerification("accent", 2); await Task.Delay(60);
        Check(Motion.Accent.Color == AppearanceController.ColorOf(0x2E7D5B), "the window did not take on the accent");
        view.ActivateForVerification("glass"); view.SelectForVerification("glass", 2); await Task.Delay(60);
        Check(vm.GlassTint == 100 && settings.Host.Tint == 1 && !vm.HasChanges, "the window did not take on the glass, or counted it as a change");
        view.SkipForVerification(); await Closed(settings); await Task.Delay(60);
        Check(vm.Theme == 2 && vm.GlassTint == 70 && vm.AccentColor == "#123456" && Motion.Accent.Color == AppearanceController.ColorOf(0x123456) && Math.Abs(settings.Host.Tint - 0.7f) < 0.001f && !vm.HasChanges, "leaving did not bring the saved look back");
        Check(File.ReadAllText(ProfileStore.Path) == Own, "trying looks changed the file");
    }
}
