using Shanjie_UI.Controls;
using Shanjie_UI.Models;
using Shanjie_UI.Setup;
using Windows.System;
namespace Shanjie_UI.Verification;

/// <summary>Quick Setup's decisions, what it writes and what it looks like, on the isolated test profile.</summary>
internal static partial class QuickSetupVerifier
{
    static void Check(bool condition, string what) { if (!condition) throw new InvalidDataException("Quick Setup: " + what); }
    const string Tuned = "[profile]\nschema=9\ninteraction=windows\n[engine]\nranking=formal\nmodel_id=builtin\nacg_pack=0\nchat_apps=line.exe\nfuzzy_zh_z=1\n[input]\nlearning=0\nkeyboard=0\ndictionary=my-words.tsv\ncontext=0\nmixed_input=0\nupstream_english=1\n[candidates]\nlayout=horizontal\nreading_panel=0\n[shortcuts]\nshift_toggle=0\n[appearance]\ntheme=2\nfont_size=22\nglass_tint=70\n";

    /// One process per phase, like reopening the settings app: the first open is due, and so is the first one after the
    /// flow was made anew. The flow phase runs every check below.
    internal static async Task RunPhase(MainWindow settings, string phase, string output)
    {
        settings.AppWindow.Move(new Windows.Graphics.PointInt32(-12000, -12000)); settings.AppWindow.Show(false);
        await Task.Delay(300);
        bool marker = QuickSetupGate.Seen;
        bool due = QuickSetupGate.Decide(marker, elevated: false, bypass: false, testProfile: false);
        switch (phase)
        {
            case "first-open":
                Check(due && !File.Exists(ProfileStore.Path), "a person with no marker and no settings should see it");
                settings.OpenQuickSetup(); await Task.Delay(300);
                Check(File.Exists(QuickSetupGate.MarkerPath), "showing did not write the marker");
                settings.QuickSetup!.SkipForVerification(); await Closed(settings);
                Check(!File.Exists(ProfileStore.Path), "skipping a fresh install wrote settings");
                break;
            case "reopen": Check(!due, "it showed again when the settings reopened"); break;
            case "after-upgrade":
                // The fixture's marker is from the earlier Quick Setup.
                Check(due, "someone who saw the earlier flow should see the new one");
                QuickSetupGate.MarkShown();
                Check(QuickSetupGate.Seen, "showing did not bring the marker up to date");
                break;
            case "flow": await Run(settings, output); break;
            default: throw new InvalidDataException(phase);
        }
        settings.Close();
    }
    /// Leaving plays a short fade before the settings come back.
    static async Task Closed(MainWindow settings)
    {
        for (int i = 0; i < 60 && settings.QuickSetup is not null; i++) await Task.Delay(50);
        Check(settings.QuickSetup is null, "the flow did not hand back to the settings");
    }

    static async Task Run(MainWindow settings, string output)
    {
        VerifyGate();
        VerifyDraft();
        await VerifyFlow(settings);
        await VerifyChoices(settings);
        await VerifyDemos(settings);
        await PracticeVerifier.VerifyPractice(settings);
        File.Delete(QuickSetupGate.MarkerPath);
    }
    static void VerifyGate()
    {
        Check(QuickSetupGate.Decide(false, false, false, false), "the plain first launch should be due");
        Check(!QuickSetupGate.Decide(true, false, false, false), "the marker should stop it");
        Check(!QuickSetupGate.Decide(false, true, false, false), "an elevated process should not show it");
        Check(!QuickSetupGate.Decide(false, false, true, false), "the bypass should stop it");
        Check(!QuickSetupGate.Decide(false, false, false, true), "a test profile should not show it");
        File.Delete(QuickSetupGate.MarkerPath);
        Check(!QuickSetupGate.Due([]), "this verification run itself is due");
        Check(QuickSetupGate.Bypassed(["app", QuickSetupGate.BypassArgument]), "the bypass argument is not read");
        Environment.SetEnvironmentVariable(QuickSetupGate.BypassVariable, "1");
        Check(QuickSetupGate.Bypassed(["app"]), "the bypass variable is not read");
        Environment.SetEnvironmentVariable(QuickSetupGate.BypassVariable, null);
        Check(!QuickSetupGate.Bypassed(["app"]), "bypassed without being asked");
        Check(!File.Exists(QuickSetupGate.MarkerPath), "the checks wrote a marker");
        // Per user: the marker sits with the profile, in the folder the native code resolves for this token.
        Check(Path.GetDirectoryName(QuickSetupGate.MarkerPath) == Path.GetDirectoryName(ProfileStore.Path), "the marker is not beside the profile");
    }
    static string Sorted(string text) => string.Join("\n", text.Split('\n').Select(line => line.Trim()).Where(line => line.Length > 0).Order(StringComparer.Ordinal));
    static void VerifyDraft()
    {
        string folder = Path.GetDirectoryName(ProfileStore.Path)!;
        void Fixture(string text) { Directory.CreateDirectory(folder); File.WriteAllText(ProfileStore.Path, text); File.Delete(QuickSetupDraft.BackupPath); }
        string Saved() => File.ReadAllText(ProfileStore.Path);
        // Personal data lives in its own files; finishing must not touch them.
        string words = Path.Combine(folder, "my-words.tsv"), memory = Path.Combine(folder, "learning-fixture.bin");
        File.WriteAllText(words, "ㄋㄧˇ 你\n"); File.WriteAllBytes(memory, [1, 2, 3, 4]);

        // Keeping everything and finishing writes nothing at all, not even a backup.
        Fixture(Tuned);
        var keep = new QuickSetupDraft();
        Check(keep.HadSettings && keep.Template == QuickTemplate.Keep, "existing settings should start from keeping them");
        Check(!keep.Changed && !keep.Apply() && Saved() == Tuned && !File.Exists(QuickSetupDraft.BackupPath), "keeping everything rewrote the file");
        // One detail on top of keeping: only that key differs from the tuned file, and the old file is backed up byte for byte.
        keep.ShiftToggle = true;
        Check(keep.Apply(), "a detail was not saved");
        Check(File.ReadAllText(QuickSetupDraft.BackupPath) == Tuned, "the backup is not the file as it was");
        var one = ProfileStore.Load();
        Check(one.Read("engine", "ranking", "") == "formal" && one.Read("appearance", "font_size", "") == "22" && one.Read("engine", "fuzzy_zh_z", "") == "1", "keeping lost a value");
        Check(ProfileDocument.Parse(Saved()).Read("candidates", "layout", "") == "horizontal", "keeping settings changed the candidate layout");
        Check(one.Read("shortcuts", "shift_toggle", "") == "1" && one.Read("input", "learning", "") == "0", "one detail changed other values");
        // Going back and undoing it restores the starting point; the backup still holds the original, not the first save.
        keep.ShiftToggle = false;
        Check(!keep.Apply() && ProfileStore.Load().Read("shortcuts", "shift_toggle", "") == "0", "undoing a detail did not restore the file");
        Check(File.ReadAllText(QuickSetupDraft.BackupPath) == Tuned, "a second save in the same run replaced the backup");

        // A template is a fresh file: the template as it ships, the carried keys, the choices, and nothing else.
        foreach (bool windowsTemplate in new[] { false, true })
        {
            Fixture(Tuned);
            var draft = new QuickSetupDraft();
            draft.Choose(windowsTemplate ? QuickTemplate.Windows : QuickTemplate.Shanjie);
            draft.ShiftToggle = false;
            Check(draft.Apply(), "a template was not saved");
            var expected = ProfileStore.Defaults(windowsTemplate);
            expected.PreserveFrom(ProfileDocument.Parse(Tuned), QuickSetupDraft.Carried);
            expected.Set("shortcuts", "shift_toggle", false);
            Check(Sorted(ProfileStore.Load().ToString()) == Sorted(expected.ToString()), $"the {(windowsTemplate ? "Windows" : "upstream")} template file is not template + carried keys + choices");
            // Byte for byte what saving that document writes.
            string written = Saved();
            ProfileStore.Save(expected.ToString());
            Check(Saved() == written, "the saved bytes differ from the expected document");
            var saved = ProfileStore.Load();
            Check(saved.Read("engine", "acg_pack", "") == "0" && saved.Read("engine", "chat_apps", "") == "line.exe" && saved.Read("input", "dictionary", "") == "my-words.tsv", "a carried key was lost");
            Check(saved.Read("engine", "ranking", "") == "auto" && saved.Read("engine", "fuzzy_zh_z", "") == "0" && saved.Read("appearance", "theme", "") == "0" && saved.Read("appearance", "font_size", "") == "16"
                && saved.Read("input", "context", "") == "1" && saved.Read("input", "learning", "") == "1", "an old value outside the carried keys came along");
            Check(File.ReadAllText(QuickSetupDraft.BackupPath) == Tuned, "the template save did not back up the old file");
        }
        Check(File.ReadAllText(words) == "ㄋㄧˇ 你\n" && File.ReadAllBytes(memory).SequenceEqual(new byte[] { 1, 2, 3, 4 }), "a personal data file was touched");
        File.Delete(words); File.Delete(memory);

        // Template values as the questions read them.
        Fixture(Tuned);
        var shanjie = new QuickSetupDraft(); shanjie.Choose(QuickTemplate.Shanjie);
        Check(shanjie.Mix == MixChoice.RawKeys && shanjie.PanelForced && shanjie.PanelShown && !shanjie.PanelChoice && shanjie.ShiftToggle && shanjie.Learning, "the upstream template values");
        var windows = new QuickSetupDraft(); windows.Choose(QuickTemplate.Windows);
        Check(windows.Mix == MixChoice.RawKeys && windows.PanelForced && windows.PanelShown && !windows.PanelChoice && windows.ShiftToggle, "the 微軟注音風格 template values");
        // Another template drops earlier details, but not learning, which is asked the same way under each.
        windows.ShiftToggle = false; windows.Learning = false; windows.Choose(QuickTemplate.Shanjie);
        Check(windows.ShiftToggle && !windows.Learning, "changing template should reset details except learning");
        var space = new QuickSetupDraft();
        // Raw-key mixing forces the panel at read time and leaves the stored choice alone.
        space.Mix = MixChoice.RawKeys;
        Check(space.PanelForced && space.PanelShown && !space.PanelChoice && space.Current.Flag("input", "mixed_input", false) && !space.Current.Flag("input", "upstream_english", true), "raw-key mixing");
        space.Mix = MixChoice.Automatic;
        Check(!space.PanelForced && !space.PanelShown, "leaving raw-key mixing should bring back the stored panel choice");
        // A fresh install starts from the default template and offers no keep; finishing writes that template.
        File.Delete(ProfileStore.Path); File.Delete(QuickSetupDraft.BackupPath);
        var fresh = new QuickSetupDraft();
        Check(!fresh.HadSettings && fresh.Template == QuickTemplate.Windows && fresh.Mix == MixChoice.RawKeys, "a fresh install's starting point");
        fresh.Choose(QuickTemplate.Shanjie);
        Check(fresh.Apply() && ProfileStore.Load().Read("profile", "interaction", "") == "shanjie" && ProfileStore.Load().Flag("input", "mixed_input", false) && ProfileStore.Load().Flag("input", "learning", false) && !File.Exists(QuickSetupDraft.BackupPath), "a fresh install's template");
        File.Delete(ProfileStore.Path);
    }
    /// The real view over the real window: skipping leaves the file, finishing updates the settings page, and the forced panel greys out.
    static async Task VerifyFlow(MainWindow settings)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(ProfileStore.Path)!);
        File.WriteAllText(ProfileStore.Path, Tuned); settings.Vm.Load();
        File.Delete(QuickSetupGate.MarkerPath); File.Delete(QuickSetupDraft.BackupPath);
        settings.OpenQuickSetup(); await Task.Delay(200);
        var view = settings.QuickSetup!;
        Check(QuickSetupGate.Seen, "opening did not write the marker");
        Check(view.StepForVerification == "welcome" && view.NextTextForVerification == "使用預設設定" && view.CustomizeOfferedForVerification && view.CustomizeTextForVerification == "自訂", "it should open on the express welcome");
        Check(view.SkipTextForVerification.Contains("保留"), "an upgrader should be offered keeping");
        Check(view.StepsForVerification.SequenceEqual(new[] { "welcome", "sentence", "mixing", "learn", "local", "keyboard", "template", "mix", "shift", "spacing", "punctuation", "simplified",
            "learning", "panel", "layout", "associations", "fuzzy", "packs", "theme", "accent", "font-size", "glass", "finish" }), "the screens of the full way");
        view.CustomizeForVerification(); await Task.Delay(60);
        Check(view.StepForVerification == "sentence" && !view.CustomizeOfferedForVerification, "Customize should enter the chapter flow");
        view.KeyForVerification(VirtualKey.Escape); await Task.Delay(60);
        Check(view.StepForVerification == "welcome", "Esc should go back");
        view.ShortWayForVerification(true); view.CustomizeForVerification(); await Task.Delay(60);
        Check(view.StepForVerification == "keyboard" && !view.StepsForVerification.Contains("panel"), "the short way should start with the first question and ask fewer");
        // Trying an answer puts it in charge; leaving puts the file back byte for byte.
        view.SelectForVerification("shift", 0); view.TryForVerification();
        Check(ProfileStore.Load().Flag("shortcuts", "shift_toggle", false) && SetupTrial.Pending, "the try box did not use the answer");
        view.SkipForVerification(); await Closed(settings);
        Check(File.ReadAllText(ProfileStore.Path) == Tuned && !File.Exists(QuickSetupDraft.BackupPath), "skipping changed the settings");
        Check(!SetupTrial.Pending, "a finished try left its snapshot");

        // Fresh install: one-click "使用預設設定" writes the default template (raw-key mixing) and closes without a redundant skip button.
        File.Delete(ProfileStore.Path); File.Delete(QuickSetupDraft.BackupPath); settings.Vm.Load();
        settings.OpenQuickSetup(); view = settings.QuickSetup!; await Task.Delay(60);
        Check(!view.SkipOfferedForVerification && view.NextTextForVerification == "使用預設設定" && view.CustomizeOfferedForVerification, "fresh welcome should hide redundant skip");
        view.NextForVerification(); await Closed(settings);
        var express = ProfileStore.Load();
        Check(express.Read("profile", "interaction", "") == "windows" && express.Flag("input", "mixed_input", false) && !express.Flag("input", "upstream_english", true), "express setup did not apply defaults");
        File.WriteAllText(ProfileStore.Path, Tuned); settings.Vm.Load(); File.Delete(QuickSetupDraft.BackupPath);

        SetupQuestion Question(string key) => view.QuestionForVerification(key);
        settings.OpenQuickSetup(true); view = settings.QuickSetup!; await Task.Delay(60);
        Check(view.SkipTextForVerification == "取消" && view.TitleForVerification == "初始設定", "reopening from settings should offer cancel");
        view.ActivateForVerification("template"); view.ChooseForVerification(QuickTemplate.Windows); await Task.Delay(60);
        view.TryForVerification();
        view.ActivateForVerification("mix");
        Check(!Question("panel").Enabled() && Question("panel").Shown == "開啟" && Question("mix").Shown == ViewModels.SettingsViewModel.RawKeyMixingName, "default raw-key mixing should force and grey the panel");
        view.SelectForVerification("mix", 0); await Task.Delay(60);
        Check(Question("panel").Enabled() && Question("panel").Shown == "關閉", "leaving raw-key mixing should free the panel");
        view.SelectForVerification("mix", 1); await Task.Delay(60);
        Check(!Question("panel").Enabled() && Question("panel").Shown == "開啟" && Question("mix").Shown == ViewModels.SettingsViewModel.RawKeyMixingName, "raw-key mixing should force and grey the panel");
        view.SelectForVerification("mix", 0); await Task.Delay(60);
        Check(Question("panel").Enabled() && Question("panel").Shown == "關閉", "leaving raw-key mixing should free the panel");
        view.SelectForVerification("shift", 1); view.SelectForVerification("learning", 0); view.SelectForVerification("panel", 1); await Task.Delay(60);
        view.ActivateForVerification("glass");
        Check(view.NextTextForVerification == "套用", "the last question should apply");
        view.NextForVerification(); await Task.Delay(60);
        Check(view.StepForVerification == "finish" && view.NextTextForVerification == "開始使用", "applying should move on to the finish");
        Check(File.ReadAllText(QuickSetupDraft.BackupPath) == Tuned, "applying a template did not back up the old file");
        Check(!SetupTrial.Pending, "applying left the try's snapshot");
        view.BackForVerification(); await Task.Delay(60);
        Check(view.StepForVerification == "glass" && !view.SkipOfferedForVerification, "skip should not be offered once the choices are saved");
        view.NextForVerification(); await Task.Delay(60);
        var saved = ProfileStore.Load();
        Check(saved.Read("profile", "interaction", "") == "windows" && saved.Read("shortcuts", "shift_toggle", "") == "0" && saved.Read("input", "learning", "") == "1" && saved.Read("candidates", "reading_panel", "") == "1"
            && saved.Read("appearance", "font_size", "") == "16" && saved.Read("input", "dictionary", "") == "my-words.tsv", "the flow's choices were not saved as a fresh template");
        view.NextForVerification(); await Closed(settings);
        Check(!settings.Vm.HasChanges && settings.Vm.ReadingPanel && !settings.Vm.ShiftToggle && settings.Vm.Learning, "the settings page did not pick up the result");

        // A profile saved with both mixing modes (兩者並用, no longer offered) loads as 原鍵混打 among the two single modes; untouched, the file stays.
        string both = Tuned.Replace("mixed_input=0", "mixed_input=1");
        File.WriteAllText(ProfileStore.Path, both); settings.Vm.Load(); File.Delete(QuickSetupDraft.BackupPath);
        settings.OpenQuickSetup(true); view = settings.QuickSetup!; await Task.Delay(60);
        Check(Question("mix").Shown == ViewModels.SettingsViewModel.RawKeyMixingName && Question("mix").Options().SequenceEqual(new[] { "自動判斷", ViewModels.SettingsViewModel.RawKeyMixingName }), "both modes should load as 原鍵混打 among the two single modes");
        view.ActivateForVerification("glass"); view.NextForVerification(); await Task.Delay(60);
        Check(File.ReadAllText(ProfileStore.Path) == both && !File.Exists(QuickSetupDraft.BackupPath), "keeping both modes untouched wrote the file");
        view.NextForVerification(); await Closed(settings);
    }
    static async Task VerifyDemos(MainWindow settings)
    {
        (string, DemoScript)[] scripts = [
            ("template", QuickSetupDemos.Template(false)), ("template", QuickSetupDemos.Template(true)), ("keep", QuickSetupDemos.Keep()),
            ("mix", QuickSetupDemos.MixAutomatic()), ("mix", QuickSetupDemos.MixRawKeys()), ("mix", QuickSetupDemos.Unchanged("維持")), ("mix", QuickSetupDemos.MixShuangpin(true)), ("mix", QuickSetupDemos.MixShuangpin(false)),
            ("shift", QuickSetupDemos.Shift(true)), ("shift", QuickSetupDemos.Shift(false)),
            ("sentence", QuickSetupDemos.WholeSentence(KeyFace.Standard)), ("mixing", QuickSetupDemos.Mixing(KeyFace.Eten)), ("sentence", QuickSetupDemos.WholeSentence(null)),
            .. new[] { 0, 1, 2, 3, 4, 5, 6 }.Select(k => ("keyboard", QuickSetupDemos.Keyboard(k, KeyFace.Standard, 0))), ("keyboard", QuickSetupDemos.Keyboard(5, KeyFace.Latin, 1)),
            ("pinyin-space", QuickSetupDemos.PinyinSpace(true)), ("pinyin-space", QuickSetupDemos.PinyinSpace(false)),
            ("learning", QuickSetupDemos.Learning(true)), ("learning", QuickSetupDemos.Learning(false)),
            ("panel", QuickSetupDemos.Panel(true, true)), ("panel", QuickSetupDemos.Panel(true, false)), ("panel", QuickSetupDemos.Panel(false, true)),
            .. new[] { 0, 1, 2 }.Select(side => ("shift-side", QuickSetupDemos.ShiftSide(side))),
            .. new[] { (true, true), (true, false), (false, true), (false, false) }.SelectMany(b => new[] {
                ("spacing", QuickSetupDemos.Spacing(b.Item1, b.Item2)), ("punctuation", QuickSetupDemos.Punctuation(b.Item1, b.Item2)), ("simplified", QuickSetupDemos.Output(b.Item1)),
                ("associations", QuickSetupDemos.Associations(b.Item1, b.Item2, false)), ("learning", QuickSetupDemos.Learning(b.Item1, b.Item2)),
                ("layout", QuickSetupDemos.Layout(b.Item1, b.Item2, 0)), ("layout", QuickSetupDemos.Layout(b.Item1, b.Item2, 5)), ("layout", QuickSetupDemos.Layout(b.Item1, b.Item2, 6)) }),
            .. Enum.GetValues<FuzzyChoice>().SelectMany(f => new[] { ("fuzzy", QuickSetupDemos.Fuzzy(f, false)), ("fuzzy", QuickSetupDemos.Fuzzy(f, true)) }),
            .. new[] { 0, 5, 6 }.SelectMany(k => new[] { ("packs", QuickSetupDemos.WordPack(true, k)), ("packs", QuickSetupDemos.WordPack(false, k)) })];
        foreach (var (name, script) in scripts)
        {
            Check(script.Keyframe >= 0 && script.Keyframe < script.Frames.Count && script.Frames.All(f => f.Ms > 0), name + " demo frames");
            foreach (var frame in script.Frames)
            {
                Check(frame.Caret <= frame.Composing.Length, name + " caret");
                if (frame.Panel is { } panel) Check(frame.MarkStart + frame.MarkLength <= panel.Length, name + " mark");
                if (frame.List is { } list) Check(list.Selected < list.Items.Length, name + " selection");
            }
        }
        // The panel marks the cursor's character inside the sentence, on its anchor's side, and nothing at the end.
        var right = QuickSetupDemos.Panel(true, true).Frames; var left = QuickSetupDemos.Panel(true, false).Frames;
        Check(right[0].MarkStart == -1 && right[1].MarkStart == right[1].Caret && left[1].MarkStart == left[1].Caret - 1, "the panel's mark");
        Check(QuickSetupDemos.Panel(false, true).Frames.All(f => f.Panel is null), "the panel showed while off");
        // It loops while animations are on and holds its key frame, with no timer, while they are off.
        File.Delete(ProfileStore.Path); settings.Vm.Load();
        settings.OpenQuickSetup(true); var view = settings.QuickSetup!; await Task.Delay(120);
        view.ActivateForVerification("template"); view.ChooseForVerification(QuickTemplate.Shanjie); await Task.Delay(120);
        var demo = view.DemoForVerification!;
        Check(demo.RunningForVerification == Motion.Animated, "the timer should run only with animations on");
        Motion.AnimationsForVerification = true; demo.RestartForVerification();
        int first = demo.FrameForVerification; await Task.Delay(900);
        Check(demo.RunningForVerification && demo.FrameForVerification != first, "the demo did not advance");
        Motion.AnimationsForVerification = false; demo.RestartForVerification(); await Task.Delay(60);
        var held = QuickSetupDemos.Template(false);
        Check(!demo.RunningForVerification && demo.FrameForVerification == held.Keyframe && demo.CaptionForVerification == held.Frames[held.Keyframe].Caption, "reduced motion should hold the key frame");
        foreach (int option in new[] { 0, 1 })
        {
            view.ChooseForVerification(option == 0 ? QuickTemplate.Shanjie : QuickTemplate.Windows); await Task.Delay(20);
        }
        // Every answer of every question, the ones an answer brings up included.
        foreach (string key in new[] { "keyboard", "shuangpin", "pinyin-space", "mix", "shift", "shift-side", "spacing", "punctuation", "simplified", "learning", "panel", "layout", "associations", "fuzzy", "packs", "theme", "accent", "font-size", "glass" })
        {
            if (key == "shuangpin") Pick(view, "雙拼"); else if (key == "pinyin-space") Pick(view, "漢語拼音，加聲調"); else if (key == "mix") view.SelectForVerification("keyboard", 0);
            if (key == "shift-side") view.SelectForVerification("shift", 0);
            view.ActivateForVerification(key); await Task.Delay(40);
            Check(view.StepForVerification == key, key + " is not asked");
            for (int option = 0; option < view.QuestionForVerification(key).Options().Length; option++)
            {
                if (!view.QuestionForVerification(key).Enabled()) break;
                view.SelectForVerification(key, option); await Task.Delay(20);
                Check(view.QuestionForVerification(key).Read() == option, $"{key} did not take answer {option}");
            }
        }
        Motion.AnimationsForVerification = null;
        view.SkipForVerification(); await Closed(settings);
        Check(!File.Exists(ProfileStore.Path), "skipping after trying every option wrote settings");
    }
    static void Pick(QuickSetupView view, string keyboard) => view.SelectForVerification("keyboard", Array.IndexOf(view.QuestionForVerification("keyboard").Options(), keyboard));
}
