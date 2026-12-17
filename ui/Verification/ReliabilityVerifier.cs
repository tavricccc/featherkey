using Microsoft.UI.Xaml.Controls;
using Shanjie_UI.Models;
using Windows.Graphics;
namespace Shanjie_UI.Verification;
internal static class ReliabilityVerifier
{
    public static async Task LearningHealth(MainWindow settings, string output, int expected)
    {
        settings.AppWindow.Move(new PointInt32(-12000,-12000)); settings.AppWindow.Show(false);
        await Task.Delay(150); settings.ShowDictionary();
        bool dirty=settings.Vm.HasChanges;
        int actual=await settings.RefreshLearningHealth();
        string message=settings.LearningHealthForVerification;
        if(actual!=expected || string.IsNullOrWhiteSpace(message)) throw new InvalidDataException($"Learning health did not reach WinUI: expected {expected}, got {actual}");
        if(message.Contains("無法儲存")!=(expected==1)) throw new InvalidDataException("Learning health message disagrees with the resident state");
        if(settings.Vm.HasChanges!=dirty) throw new InvalidDataException("Reading storage health modified settings");
        using(var file=File.Create(Path.Combine(output,"checks.json")))
        using(var writer=new System.Text.Json.Utf8JsonWriter(file))
            new System.Text.Json.Nodes.JsonObject{["expected"]=expected,["actual"]=actual,["message"]=message,["settings_unchanged"]=true}.WriteTo(writer);
        settings.Close();
    }
    public static async Task Run(MainWindow settings, string output)
    {
        settings.AppWindow.Move(new PointInt32(-12000, -12000)); settings.AppWindow.Show(false); await Task.Delay(300);
        string folder = Path.GetDirectoryName(ProfileStore.Path)!; Directory.CreateDirectory(folder);
        File.WriteAllText(ProfileStore.Path, ProfileStore.Defaults(true).ToString());
        byte[] profile = File.ReadAllBytes(ProfileStore.Path);
        settings.Vm.DictionaryText = "ㄋㄧˇ 你\rㄏㄠˇ 好"; settings.Vm.HasChanges = true;
        string draft = settings.Vm.DictionaryText;
        settings.ShowSection(0);
        foreach (int theme in new[] { 1, 2 }) {
            settings.Vm.Theme = theme; await Task.Delay(180);
            settings.CaptureElement.UpdateLayout();
        }
        settings.ShowDictionary();
        var learning = Path.Combine(folder, "learning.tsv");
        File.WriteAllText(learning, "public fixture learning data");
        string name = "Local\\ShanjieLearning-" + folder.ToUpperInvariant().Replace('\\', '_');
        using (var mutex = new Mutex(false, name)) {
            if (!mutex.WaitOne(1000)) throw new TimeoutException("Fixture learning lock unavailable");
            try { await settings.ClearLearningConfirmed(); }
            finally { mutex.ReleaseMutex(); }
        }
        if (settings.FeedbackForVerification != InfoBarSeverity.Error || !settings.Vm.Status.Contains("其他程式正在更新"))
            throw new InvalidDataException("Native learning timeout escaped the handler or was reported as success");
        CheckDraft(); if (!File.Exists(learning)) throw new InvalidDataException("Busy clear changed learning data");
        settings.CaptureElement.UpdateLayout();
        Directory.CreateDirectory(Path.Combine(folder, "learning.tsv.tmp"));
        await settings.ClearLearningConfirmed();
        if (settings.FeedbackForVerification != InfoBarSeverity.Error || !settings.Vm.Status.Contains("清除操作未完成"))
            throw new InvalidDataException("Partial clear failure was not reported");
        CheckDraft(); if (File.Exists(learning)) throw new InvalidDataException("Partial clear fixture did not reach the expected stage");
        Directory.Delete(Path.Combine(folder, "learning.tsv.tmp"));
        await settings.ClearLearningConfirmed(); CheckDraft();
        if (settings.FeedbackForVerification != InfoBarSeverity.Success || !File.Exists(Path.Combine(folder, "learning.epoch")))
            throw new InvalidDataException("Clear retry did not complete or update the epoch");
        settings.CaptureElement.UpdateLayout();
        await DictionaryVerifier.Run(settings, Path.Combine(output, "dictionary"), null);
        File.WriteAllText(Path.Combine(output, "checks.txt"), "PASS native learning timeout; partial clear and retry; draft and profile preservation; actual multiline TextBox round trip");
        void CheckDraft() {
            if (settings.Vm.DictionaryText != draft || !settings.Vm.HasChanges || !File.ReadAllBytes(ProfileStore.Path).SequenceEqual(profile))
                throw new InvalidDataException("Learning operation changed the unsaved draft or profile");
        }
    }
}
