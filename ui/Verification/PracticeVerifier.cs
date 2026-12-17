using Microsoft.UI.Xaml.Automation.Peers;
using Shanjie_UI.Models;
using Shanjie_UI.Setup;
namespace Shanjie_UI.Verification;

/// <summary>The finish: what ticks a practice task, the way back from an answer, and that a word added meanwhile is kept.</summary>
internal static class PracticeVerifier
{
    static void Check(bool condition, string what) { if (!condition) throw new InvalidDataException("Initial setup practice: " + what); }
    /// What the add-word popup's save does: a new dictionary file and a profile pointing at it.
    static string AddWord(string row)
    {
        string name = PersonalDictionary.Save(row, Path.GetDirectoryName(ProfileStore.Path)!);
        var profile = ProfileStore.Load(); profile.Set("input", "dictionary", name); ProfileStore.Save(profile.ToString());
        return name;
    }
    static string Dictionary() => ProfileStore.Load().Read("input", "dictionary", "");
    /// A first install has no settings file, so no personal dictionary is named yet; applying must not name an empty one.
    static async Task VerifyFirstInstall(MainWindow settings)
    {
        File.Delete(ProfileStore.Path); settings.Vm.Load();
        settings.OpenQuickSetup(); await Task.Delay(120);
        var view = settings.QuickSetup!;
        view.SelectForVerification("shift", 1); view.TryForVerification(); view.ActivateForVerification("finish");
        Check(File.Exists(ProfileStore.Path) && SetupPractice.Words().Length == 0, "a first install's dictionary could not be read after applying");
        await Task.Delay(200);
        AddWord("ㄕˋ 試\n");
        for (int i = 0; i < 40 && view.PracticeDoneForVerification.Count < 1; i++) await Task.Delay(50);
        Check(view.PracticeDoneForVerification.SequenceEqual(["word"]), "a first install's added word was not noticed");
        view.NextForVerification();
        for (int i = 0; i < 60 && settings.QuickSetup is not null; i++) await Task.Delay(50);
        Check(settings.QuickSetup is null, "a first install's finish did not hand back to the settings");
    }
    internal static async Task VerifyPractice(MainWindow settings)
    {
        await VerifyFirstInstall(settings);
        File.WriteAllText(ProfileStore.Path, ProfileStore.Defaults(true).ToString()); settings.Vm.Load();
        settings.OpenQuickSetup(true); await Task.Delay(120);
        var view = settings.QuickSetup!;
        // A word added while trying survives giving the answers up.
        view.SelectForVerification("shift", 1); view.TryForVerification();
        string tried = AddWord("ㄕˋ 試\n");
        Check(view.Abandon() && Dictionary() == tried && ProfileStore.Load().Flag("shortcuts", "shift_toggle", false), "a word added during a try was lost");

        view.ActivateForVerification("finish"); await Task.Delay(200);
        Check(view.StepForVerification == "finish" && view.PracticeDoneForVerification.Count == 0, "practice started out done");
        async Task Type(string text, params string[] done)
        {
            view.PracticeForVerification(text); await Task.Delay(60);
            Check(view.PracticeDoneForVerification.SequenceEqual(done), $"typing left [{string.Join(", ", view.PracticeDoneForVerification)}] done instead of [{string.Join(", ", done)}]");
        }
        await Type("你好 a"); await Type("妳好", "pick"); await Type("hello", "pick"); await Type("我在用Notion", "pick", "mix"); await Type("★", "pick", "mix", "symbol");
        string added = AddWord("ㄕˋ 試\nㄑㄧㄥ-ㄩˇ 輕羽\n");
        for (int i = 0; i < 40 && view.PracticeDoneForVerification.Count < 4; i++) await Task.Delay(50);
        Check(view.PracticeDoneForVerification.Contains("word"), "adding a word was not noticed");

        // Every answer leads back to its question, and applying again keeps the word.
        var rows = view.AnswersForVerification();
        Check(rows.Count == view.StepsForVerification.Count - 6, "the answers do not list every question");
        ((Microsoft.UI.Xaml.Automation.Provider.IInvokeProvider)new ButtonAutomationPeer(rows[^1]).GetPattern(PatternInterface.Invoke)).Invoke();
        await Task.Delay(120);
        Check(view.StepForVerification == view.StepsForVerification[^2], "an answer did not lead to its question");
        view.SelectForVerification("learning", 1); view.ActivateForVerification("finish"); await Task.Delay(60);
        Check(view.StepForVerification == "finish" && Dictionary() == added && !ProfileStore.Load().Flag("input", "learning", true), "applying again lost the added word");
        view.NextForVerification();
        for (int i = 0; i < 60 && settings.QuickSetup is not null; i++) await Task.Delay(50);
        Check(settings.QuickSetup is null, "the finish did not hand back to the settings");
        File.Delete(ProfileStore.Path); settings.Vm.Load();
    }
}
