using System.Text.RegularExpressions;
using Shanjie_UI.Interop;
using Shanjie_UI.Models;
namespace Shanjie_UI.Setup;

/// <summary>One thing to try on the finish. <see cref="Typed"/> looks at the try box; without it the task is adding a word.</summary>
internal sealed record PracticeTask(string Key, string Title, string How, Func<string, bool>? Typed);

/// <summary>
/// What there is to practise with the saved answers. The text of the try box is only compared, never kept, and an
/// added word is noticed by the profile file changing, not by asking again and again.
/// </summary>
internal static partial class SetupPractice
{
    internal static IReadOnlyList<PracticeTask> Tasks(QuickSetupDraft draft)
    {
        var profile = draft.Current;
        List<PracticeTask> tasks = [];
        // Simplified output turns 妳 into 你, so the box could not show which one was picked.
        if (!profile.Flag("input", "simplified_output", false))
            tasks.Add(new("pick", "選字", $"打「你好」，{Open(draft)}改選「妳好」。", text => text.Contains("妳好", StringComparison.Ordinal)));
        tasks.Add(new("mix", "中文夾英文", Mix(draft), text => Han().IsMatch(text) && Latin().IsMatch(text)));
        tasks.Add(new("symbol", "符號面板", "右鍵點工作列的「中／A」，選「符號…」，放一個 ★。", text => text.Contains('★')));
        if (profile.Flag("shortcuts", "add_word", true)) tasks.Add(new("word", "加入自己的詞", $"反白剛打好的詞，{AddWord(profile)}，再按「加入」。", null));
        return tasks;
    }
    static string Open(QuickSetupDraft draft) => !draft.IsZhuyin ? "" : draft.WindowsInteraction ? "先按 Home 再按 ↓，" : "按空白";
    static string Mix(QuickSetupDraft draft)
    {
        // Double Pinyin only judges words like CP值; a whole English word still needs the switch.
        bool judged = draft.Mix switch { MixChoice.RawKeys => draft.IsZhuyin, MixChoice.Automatic => draft.IsZhuyin && draft.SupportsAutomatic, _ => false };
        return judged ? "不用切換，直接打「我在用 notion」。" : draft.ShiftToggle ? "打幾個中文字，單按一下 Shift，再打 hello。" : "打幾個中文字，點一下工作列的「中／A」，再打 hello。";
    }
    static string AddWord(ProfileDocument profile) => profile.Number("shortcuts", "add_word_shortcut", 0) == 1 ? "按 Ctrl＋Shift＋F12"
        : profile.Number("shortcuts", "add_word_side", 0) switch { 1 => "連按兩下左 Ctrl", 2 => "連按兩下右 Ctrl", _ => "連按兩下 Ctrl" };
    [GeneratedRegex(@"\p{IsCJKUnifiedIdeographs}")] private static partial Regex Han();
    [GeneratedRegex("[A-Za-zＡ-Ｚａ-ｚ]{2,}")] private static partial Regex Latin();

    internal static string Words() => Native.Take(Native.sj_profile_words(ProfileStore.Load().ToString()));
}

/// <summary>Tells once when the personal dictionary is no longer what it was; saving a word rewrites the profile file.</summary>
internal sealed partial class AddedWordWatch : IDisposable
{
    readonly FileSystemWatcher watcher;
    readonly string before = SetupPractice.Words();
    readonly Microsoft.UI.Dispatching.DispatcherQueue queue;
    readonly Action added;
    bool done;
    internal AddedWordWatch(Microsoft.UI.Dispatching.DispatcherQueue queue, Action added)
    {
        (this.queue, this.added) = (queue, added);
        string folder = Path.GetDirectoryName(ProfileStore.Path)!;
        Directory.CreateDirectory(folder);
        watcher = new(folder, Path.GetFileName(ProfileStore.Path)) { NotifyFilter = NotifyFilters.FileName | NotifyFilters.LastWrite | NotifyFilters.Size };
        watcher.Changed += Look; watcher.Created += Look; watcher.Renamed += Look;
        watcher.EnableRaisingEvents = true;
    }
    void Look(object sender, FileSystemEventArgs args) => queue.TryEnqueue(() =>
    {
        if (done) return;
        // The file can still be busy; the event of its last write brings us here again.
        try { if (SetupPractice.Words() == before) return; }
        catch (Exception error) when (error is IOException or InvalidDataException or UnauthorizedAccessException) { return; }
        Dispose(); added();
    });
    public void Dispose() { done = true; watcher.Dispose(); }
}
