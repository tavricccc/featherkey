using System.Security.Principal;
using Shanjie_UI.Interop;
using Shanjie_UI.Models;
namespace Shanjie_UI.Setup;

/// <summary>
/// Whether the settings app opens with Quick Setup. The marker is a file beside profile.ini, so it belongs to this
/// Windows user and survives upgrades; like update-auto.txt it stays out of the profile, which presets rewrite.
/// It is written when the flow first shows, so skipping or closing it counts as seen, until a later <see cref="Revision"/>. Removing the settings removes it too.
/// </summary>
internal static class QuickSetupGate
{
    internal const string OpenArgument = "--quick-setup", BypassArgument = "--no-quick-setup", BypassVariable = "SHANJIE_NO_QUICK_SETUP";
    internal static string MarkerPath => Path.Combine(Path.GetDirectoryName(ProfileStore.Path)!, "quick-setup.txt");
    /// Bumped when the setup is new enough that people who saw an earlier one should see it once more.
    internal const int Revision = 2;
    const string RevisionLine = "revision ";
    internal static bool Seen => File.Exists(MarkerPath) && File.ReadLines(MarkerPath).Any(line => line.StartsWith(RevisionLine, StringComparison.Ordinal) && int.TryParse(line.AsSpan(RevisionLine.Length), out int seen) && seen >= Revision);
    /// Only a person's own, unelevated settings launch shows it: a test profile or an elevated process is an automated
    /// or administrative run, whose folder may not even be that person's.
    internal static bool Decide(bool seen, bool elevated, bool bypass, bool testProfile) => !seen && !elevated && !bypass && !testProfile;
    internal static bool Bypassed(string[] arguments) => arguments.Contains(BypassArgument) || Environment.GetEnvironmentVariable(BypassVariable) == "1";
    internal static bool Due(string[] arguments) => Decide(Seen, Elevated(), Bypassed(arguments), Environment.GetEnvironmentVariable("SHANJIE_TEST_PROFILE") == "1");
    internal static void MarkShown()
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(MarkerPath)!);
            File.WriteAllText(MarkerPath, $"{RevisionLine}{Revision}\nshown {typeof(QuickSetupGate).Assembly.GetName().Version} {DateTime.UtcNow:O}\n");
        }
        // Without the file it shows again next time, which is better than failing to open the settings.
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
    }
    internal static bool Elevated() { using var identity = WindowsIdentity.GetCurrent(); return new WindowsPrincipal(identity).IsInRole(WindowsBuiltInRole.Administrator); }
}

internal enum QuickTemplate { Keep, Shanjie, Windows }
internal enum MixChoice { Automatic, RawKeys, Off }

/// <summary>
/// What Quick Setup would save. With a template it is a fresh profile: that template file as it ships, then the few
/// <see cref="Carried"/> keys from the saved profile, then the person's choices; nothing else from the old file comes
/// along. "Keep my settings" is the saved profile plus only the keys the person changed. Apart from the try box
/// (<see cref="SetupTrial"/>), nothing is written until <see cref="Apply"/>; the file it replaces is copied once to <see cref="BackupPath"/> first, and keeping without a
/// change writes nothing. Dictionary and learning files are separate and never touched.
/// </summary>
internal sealed partial class QuickSetupDraft
{
    /// Carried into a template: what a template never decides and what would hurt to lose — the chosen language
    /// model, the word packs, the chat-app list, the personal dictionary file and the keyboard layout (a person on
    /// 倚天 could not type on the standard one). A subset of `PERSONAL` in shared/src/profile.rs.
    internal static readonly (string Section, string Key)[] Carried = [
        ("engine", "model_id"), ("engine", "model_revision"), ("engine", "acg_pack"), ("engine", "it_pack"), ("engine", "beauty_pack"), ("engine", "meme_pack"), ("engine", "quote_pack"), ("engine", "medical_pack"), ("engine", "legal_pack"),
        ("engine", "chat_apps"), ("input", "dictionary"), ("input", "english_writings"), ("input", "keyboard"), ("input", "shuangpin_scheme"), ("input", "shuangpin_revision"), ("input", "raw_preedit")];
    internal static string BackupPath => ProfileStore.Path + ".before-quick-setup.bak";
    readonly string baseline;
    readonly ProfileDocument saved;
    readonly Dictionary<(string Section, string Key), object> choices = [];
    readonly SetupTrial trial = new();
    bool wrote;
    internal QuickSetupDraft()
    {
        HadSettings = File.Exists(ProfileStore.Path);
        baseline = ProfileStore.Load().ToString();
        saved = ProfileDocument.Parse(baseline);
        Template = HadSettings ? QuickTemplate.Keep : QuickTemplate.Windows;
    }
    /// A settings file exists: the person may have tuned it, so the flow starts from keeping it.
    internal bool HadSettings { get; }
    internal QuickTemplate Template { get; private set; }
    /// Asked the same way under every template, so another template leaves them alone.
    // A property: the lists it joins are static fields of the other file, whose order of initialisation is not defined.
    static string[] Independent => ["learning", "keyboard", "shuangpin_scheme", "pinyin_space_converts", "shift_side", "cjk_spacing", "zhuyin_only", "simplified_output",
        .. SoundPairs, .. Packs, "theme", "accent", "accent_color", "font_size", "glass_tint"];
    /// Another template means other starting values, so the other earlier choices go.
    internal void Choose(QuickTemplate template)
    {
        if (template == Template) return;
        Template = template;
        foreach (var key in choices.Keys.Where(k => !Independent.Contains(k.Key)).ToList()) choices.Remove(key);
    }
    internal ProfileDocument Current
    {
        get
        {
            var document = Starting;
            foreach (var (place, value) in choices) document.Set(place.Section, place.Key, value);
            return document;
        }
    }
    /// What the template, or keeping, gives before any answer; a fresh copy each time.
    ProfileDocument Starting
    {
        get
        {
            if (Template == QuickTemplate.Keep) return ProfileDocument.Parse(baseline);
            var document = ProfileStore.Defaults(Template == QuickTemplate.Windows);
            document.PreserveFrom(saved, Carried);
            return document;
        }
    }
    internal bool Changed => !Lines(Current.ToString()).SequenceEqual(Lines(baseline));
    static IEnumerable<string> Lines(string text) => text.Split('\n').Select(line => line.Trim()).Where(line => line.Length > 0).Order(StringComparer.Ordinal);
    /// Saves the result; going back and changing it rewrites it from the same starting point. Returns whether the file
    /// now holds the flow's result rather than what was there before.
    internal bool Apply()
    {
        bool changed = Template != QuickTemplate.Keep || Changed;
        if (!changed && !wrote) { trial.Restore(); return false; }
        // One copy of the file as it was before this run; a second save in the same run must not overwrite it with the first.
        if (!wrote && SetupTrial.Original is { } original) File.Copy(original, BackupPath, overwrite: true);
        ProfileStore.Save(Writable());
        trial.Keep();
        wrote = true;
        int keyboard = Current.Number("input", "keyboard", 0);
        if (keyboard is 1 or 2) Native.sj_set_listed_keyboard((uint)keyboard);
        return changed;
    }
    /// The try box types with the answers so far; <see cref="Abandon"/> takes that back.
    internal void Try() { if (wrote || Template != QuickTemplate.Keep || Changed) trial.Show(Writable()); else trial.Restore(); }
    internal void Abandon() => trial.Restore();
    string Writable()
    {
        var document = Current;
        // The settings page makes the same correction when it loads a keyboard that is no longer installed.
        int keyboard = document.Number("input", "keyboard", 0);
        if ((keyboard == 1 && (Installed & 1) == 0) || (keyboard == 2 && (Installed & 2) == 0)) document.Set("input", "keyboard", 0);
        // A word added while the setup is open moved this pointer; the starting point would lose the word. A first install names none yet.
        if (SetupTrial.Dictionary() is { Length: > 0 } words) document.Set("input", "dictionary", words);
        return document.ToString();
    }
    void Set(string section, string key, object value) => choices[(section, key)] = value;

    internal bool WindowsInteraction => Current.Read("profile", "interaction", "windows") == "windows";
    /// Bit 1: the standard Zhuyin layout is registered; bit 2: 倚天.
    static uint Installed => Native.sj_installed_keyboards();
    /// Bit 1: Standard is in the user's Windows input list; bit 2: 倚天.
    static uint Listed => Native.sj_listed_keyboards();
    internal static bool BothZhuyinInstalled => (Installed & 3) == 3;
    internal static bool BothZhuyinListed => BothZhuyinInstalled && (Listed & 3) == 3;
    internal int Keyboard { get => Current.Number("input", "keyboard", 0); set => Set("input", "keyboard", value); }
    internal int ShuangpinScheme { get => Current.Number("input", "shuangpin_scheme", 0); set => Set("input", "shuangpin_scheme", value); }
    internal bool PinyinSpaceConverts { get => Current.Flag("input", "pinyin_space_converts", false); set => Set("input", "pinyin_space_converts", value); }
    /// The Zhuyin layout keys go by; 跟隨清單 follows what is listed (or installed if only one is).
    internal bool IsEten => Keyboard == 2 || (Keyboard == 0 && (BothZhuyinInstalled ? (Listed & 3) == 2 : (Installed & 3) == 2));
    internal bool IsZhuyin => Keyboard < 3;
    /// The upstream judgement works on the standard layout and Double Pinyin (`Document::mixing_choice_available`); 跟隨配置 follows what is active.
    internal bool SupportsAutomatic => IsShuangpin || Keyboard == 1 || (Keyboard == 0 && !IsEten);

    internal MixChoice Mix
    {
        get
        {
            // One choice; raw-key mixing wins over upstream English, as Document::migrate stores it.
            var d = Current;
            // Double Pinyin has no raw-key mixing and runs the judgement for either (`Document::upstream_english`).
            return d.Flag("input", "mixed_input", false) ? IsShuangpin ? MixChoice.Automatic : MixChoice.RawKeys : d.Flag("input", "upstream_english", false) ? MixChoice.Automatic : MixChoice.Off;
        }
        set
        {
            Set("input", "mixed_input", value == MixChoice.RawKeys);
            Set("input", "upstream_english", value == MixChoice.Automatic);
        }
    }
    /// `Document::reading_panel`: raw-key mixing forces the panel at read time and leaves the stored choice alone.
    internal bool PanelForced => IsZhuyin && Current.Flag("input", "mixed_input", false);
    internal bool PanelChoice { get => Current.Flag("candidates", "reading_panel", false); set => Set("candidates", "reading_panel", value); }
    internal bool PanelShown => PanelForced || PanelChoice;
    internal bool ShiftToggle { get => Current.Flag("shortcuts", "shift_toggle", true); set => Set("shortcuts", "shift_toggle", value); }
    internal bool Learning { get => Current.Flag("input", "learning", true); set => Set("input", "learning", value); }
}
