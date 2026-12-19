using System.Collections.ObjectModel;
using System.Diagnostics;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
using Shanjie_UI.Controls;
using Shanjie_UI.Models;
using Shanjie_UI.Setup;
namespace Shanjie_UI;

/// <summary>Install (from the package) or uninstall (from the installed copy) front end for featherkey-manager.</summary>
public sealed partial class SetupWindow : UserControl
{
    internal enum Page { Welcome, Uninstall, Progress, Done }
    private readonly bool uninstalling;
    private readonly ObservableCollection<SetupStep> steps = [];
    private SetupStatus? status;
    private SetupResult? result;
    private Page page;
    private bool running;
    private bool updating;

    public SetupWindow(bool uninstall)
    {
        uninstalling = uninstall;
        InitializeComponent();
        string title = uninstall ? "解除安裝輕羽注音" : "安裝輕羽注音";
        Host = new Glass.GlassWindow(this, title, 500, 580, resizable: false); TitleText.Text = title;
        Host.SetCaption(AppTitleBar);
        Steps.ItemsSource = steps;
        ResetSteps();
        // Closing mid-install would hide the outcome; the manager itself still finishes or rolls back.
        Host.CanClose = () => !running;
        Closed += (_, _) => { if (uninstalling) UninstallCopy.RemoveAfterExit(); };
        Show(uninstall ? Page.Uninstall : Page.Welcome);
    }

    private void ResetSteps()
    {
        steps.Clear();
        foreach (var (stage, label, matches) in uninstalling ? SetupStages.Uninstall : SetupStages.Install)
            steps.Add(new(stage, label, matches));
    }

    private bool IsUpgrade => updating || (status?.Installed == true && status.InstalledVersion != status.PackageVersion);
    private bool IsReinstall => !updating && status?.Installed == true && status.InstalledVersion == status.PackageVersion;

    internal Glass.GlassWindow Host { get; }
    internal Microsoft.UI.Windowing.AppWindow AppWindow => Host.AppWindow;
    internal nint Handle => Host.Handle;
    internal event EventHandler? Closed { add => Host.Closed += value; remove => Host.Closed -= value; }
    internal void Activate() => Host.Activate();
    internal void Close() => Host.Close();
    private void MinimizeWindow(object sender, RoutedEventArgs args) => Host.Minimize(true);
    private void CloseWindow(object sender, RoutedEventArgs args) { if (Host.CanClose()) Host.Close(); }
    internal FrameworkElement CaptureElement => Root;
    internal void SetThemeForVerification(ElementTheme theme) => Root.RequestedTheme = theme;
    internal IReadOnlyList<SetupStep> StepsForVerification => steps;
    internal string PrimaryForVerification => PrimaryButton.Visibility == Visibility.Visible ? (string)PrimaryButton.Content : "";
    internal bool PrimaryEnabledForVerification => PrimaryButton.IsEnabled;
    internal void ShowStatusErrorForVerification(string message) { StatusError.Message = message; StatusError.IsOpen = true; }

    internal async Task LoadStatus()
    {
        try { ShowStatus(await SetupRunner.Status()); }
        catch (Exception error)
        {
            StatusError.Message = error.Message; StatusError.IsOpen = true;
            if (!uninstalling) PrimaryButton.IsEnabled = false;
        }
    }

    internal void ShowStatus(SetupStatus value)
    {
        status = value; StatusError.IsOpen = false;
        bool upgrade = IsUpgrade, reinstall = IsReinstall;
        WelcomeTitle.Text = upgrade ? "更新輕羽注音" : reinstall ? "重新安裝輕羽注音" : "安裝輕羽注音";
        VersionPill.Visibility = Visibility.Visible;
        VersionPillText.Text = upgrade ? $"{value.InstalledVersion} → {value.PackageVersion}" : $"版本 {value.PackageVersion}";
        WelcomeText.Text = !value.Installed ? "這台電腦還沒有安裝輕羽注音，將進行全新安裝。"
            : reinstall ? $"已安裝相同版本 {value.InstalledVersion}，將重新安裝並修復註冊。"
            : "個人詞庫、選字學習與設定都會完整保留。";
        WelcomePrivacy.Text = value.Installed
            ? "更新時會保留你的個人詞庫、選字學習與所有設定。"
            : "輸入內容、詞庫與選字學習皆留在本機，不上傳雲端。";
        WelcomeTarget.Text = value.Target.Length == 0 ? "" : value.Target;
        if (value.InstalledVersion is { } installed) UninstallTitle.Text = $"解除安裝輕羽注音 {installed}";
        if (page == Page.Welcome) PrimaryButton.Content = InstallActionLabel();
        PrimaryButton.IsEnabled = true;
    }

    private string InstallActionLabel() => IsUpgrade ? "更新" : IsReinstall ? "重新安裝" : "安裝";

    internal void Show(Page next)
    {
        page = next;
        foreach (var (panel, which) in new (StackPanel, Page)[] { (WelcomePage, Page.Welcome), (UninstallPage, Page.Uninstall), (ProgressPage, Page.Progress), (DonePage, Page.Done) })
            panel.Visibility = which == next ? Visibility.Visible : Visibility.Collapsed;
        bool opensSettings = next == Page.Done && !uninstalling && result?.Outcome == SetupOutcome.Succeeded;
        SecondaryButton.Content = next == Page.Done ? "關閉" : "取消";
        SecondaryButton.Visibility = next == Page.Progress || (next == Page.Done && !opensSettings) ? Visibility.Collapsed : Visibility.Visible;
        PrimaryButton.Visibility = next == Page.Progress ? Visibility.Collapsed : Visibility.Visible;
        PrimaryButton.Content = next switch
        {
            Page.Welcome => InstallActionLabel(),
            Page.Uninstall => "解除安裝",
            _ => opensSettings ? "開啟設定" : "關閉",
        };
        PrimaryButton.IsEnabled = next != Page.Welcome || status is not null;
        CloseButton.IsEnabled = next != Page.Progress;
    }

    private void Secondary(object sender, RoutedEventArgs args) => Close();
    private async void Primary(object sender, RoutedEventArgs args)
    {
        switch (page)
        {
            case Page.Welcome:
                await Execute(() => InstallWithModels());
                break;
            case Page.Uninstall: await Execute(() => SetupRunner.Uninstall(DataChoice.SelectedIndex == 1, Apply)); break;
            case Page.Done when !uninstalling && result?.Outcome == SetupOutcome.Succeeded: OpenSettings(); break;
            default: Close(); break;
        }
    }

    /// <summary>The settings app's updater started this run: install preserving the existing keyboard list and reopen the
    /// settings when it succeeds, after any notice about programs to reopen is dismissed; a failure stays on the done page like a manual install.</summary>
    internal async Task InstallUpdate()
    {
        if (status is null) return;
        updating = true;
        await Execute(() => InstallWithModels());
        if (result?.Outcome == SetupOutcome.Succeeded) OpenSettings();
    }

    /// <summary>Downloads the built-in models the package leaves out and the current install lacks, then installs.
    /// The online installer carries none; an update usually needs none, since unchanged files are reused.</summary>
    private async Task<SetupResult> InstallWithModels()
    {
        await BundleExtraction.WaitReady(ShowExtraction);
        Progress.IsIndeterminate = true;
        ProgressText.Text = "正在檢查所需模型…";
        var needed = await SetupRunner.ModelsNeeded();
        if (needed.Count > 0)
        {
            int total = Math.Max(1, (int)Math.Ceiling(needed.Sum(m => m.Size) / 1048576d));
            Apply(new(SetupStages.Download, "started", "", 0, total));
            var receivedByModel = new long[needed.Count];
            int lastReported = -1;
            using var gate = new SemaphoreSlim(Math.Min(4, needed.Count));
            await Task.WhenAll(needed.Select(async (model, index) =>
            {
                await gate.WaitAsync();
                try
                {
                    await ModelCatalog.BuiltinAsset(model.Release, model.Filename, model.Size, model.Sha256,
                        received =>
                        {
                            Volatile.Write(ref receivedByModel[index], received);
                            long sum = 0;
                            for (int i = 0; i < receivedByModel.Length; i++) sum += Volatile.Read(ref receivedByModel[i]);
                            int mb = (int)(sum / 1048576);
                            if (mb != Interlocked.Exchange(ref lastReported, mb))
                                DispatcherQueue.TryEnqueue(() => Apply(new(SetupStages.Download, "running", "", mb, total)));
                        }, CancellationToken.None);
                }
                finally { gate.Release(); }
            }));
            Apply(new(SetupStages.Download, "succeeded", "", total, total));
        }
        ShowAuthorization();
        var outcome = await SetupRunner.Install(Apply, needed.Count > 0 ? ModelCatalog.AssetsFolder : null);
        // Installed now; the copies under the user's folder are no longer needed.
        if (outcome.Outcome == SetupOutcome.Succeeded)
            foreach (var model in needed) { try { File.Delete(Path.Combine(ModelCatalog.AssetsFolder, model.Sha256)); } catch (IOException) { } catch (UnauthorizedAccessException) { } }
        return outcome;
    }

    private void ShowAuthorization()
    {
        Progress.IsIndeterminate = true;
        ProgressText.Text = QuickSetupGate.Elevated()
            ? (IsUpgrade ? "正在啟動更新工具…" : "正在啟動安裝工具…")
            : "正在等待 Windows 授權，請確認「使用者帳戶控制」提示…";
    }

    private async Task Execute(Func<Task<SetupResult>> operation)
    {
        running = true;
        ResetSteps();
        ProgressTitle.Text = uninstalling ? "正在解除安裝" : IsUpgrade ? "正在更新" : IsReinstall ? "正在重新安裝" : "正在安裝";
        Show(Page.Progress);
        if (uninstalling) ShowAuthorization();
        SetupResult outcome;
        try { outcome = await operation(); }
        catch (Exception error) { outcome = new(SetupOutcome.Failed, error.Message); }
        finally { running = false; }
        Finish(outcome);
        if (outcome.Outcome == SetupOutcome.Succeeded && outcome.InUse.Count > 0)
            await InUseNotice.Dialog(outcome.InUse, uninstalling).ShowAsync(Host, Root.RequestedTheme);
    }

    /// <summary>The single-file installer is still writing the models and data.</summary>
    private void ShowExtraction(double percent)
    {
        ProgressText.Text = $"正在解開安裝檔案… {percent:F0}%";
        Progress.IsIndeterminate = false;
        Progress.Value = percent;
    }

    private void UpdateOverallProgress(double subFraction = 0)
    {
        if (steps.Count == 0) return;
        int done = steps.Count(s => s.State == StepState.Succeeded);
        double fraction = Math.Clamp((done + Math.Clamp(subFraction, 0, 1)) / steps.Count, 0, 1);
        Progress.IsIndeterminate = false;
        Progress.Value = fraction * 100.0;
    }

    internal void Apply(SetupEvent item)
    {
        if (item.Stage == "Result") return;
        var step = steps.FirstOrDefault(s => s.Covers(item.Stage));
        if (step is null)
        {
            step = new(item.Stage, SetupStages.Label(item.Stage));
            if (item.Stage == SetupStages.Download) steps.Insert(0, step);
            else steps.Add(step);
        }
        bool isLastSubStage = item.Stage == step.Matches[^1];
        step.State = item.Status switch
        {
            "succeeded" => isLastSubStage ? StepState.Succeeded : StepState.Running,
            "failed" => StepState.Failed,
            _ => StepState.Running,
        };
        if (step.State == StepState.Running)
        {
            bool counted = item.Done is { } done && item.Total is > 0;
            double sub = counted ? (double)item.Done!.Value / item.Total!.Value : 0;
            if (counted && item.Stage == SetupStages.Download)
            {
                step.Detail = $"{item.Done} / {item.Total} MB";
                ProgressText.Text = $"{step.Label}… {item.Done} / {item.Total} MB";
            }
            else if (counted)
            {
                step.Detail = $"{Math.Min(100, (int)(sub * 100))}%";
                ProgressText.Text = $"{step.Label}…";
            }
            else
            {
                ProgressText.Text = $"{step.Label}…";
            }
            UpdateOverallProgress(sub);
        }
        else if (step.State == StepState.Succeeded)
        {
            UpdateOverallProgress();
        }
    }

    internal void Finish(SetupResult outcome)
    {
        result = outcome;
        // A stopped run leaves its current step unfinished; show where it ended.
        foreach (var step in steps.Where(s => s.State == StepState.Running))
            step.State = outcome.Outcome == SetupOutcome.Succeeded ? StepState.Succeeded : StepState.Failed;
        bool upgrade = IsUpgrade, reinstall = IsReinstall;
        string version = status?.PackageVersion ?? "";
        (DoneTitle.Text, DoneSummary.Text) = (outcome.Outcome, uninstalling, upgrade, reinstall) switch
        {
            (SetupOutcome.Succeeded, false, true, _) => ("更新完成", version.Length > 0 ? $"輕羽注音已更新至 {version}" : "輕羽注音已更新完成"),
            (SetupOutcome.Succeeded, false, false, true) => ("重新安裝完成", "輕羽注音已可使用"),
            (SetupOutcome.Succeeded, false, false, false) => ("安裝完成", "輕羽注音已可使用"),
            (SetupOutcome.Succeeded, true, _, _) => ("已解除安裝", "輕羽注音已移除"),
            (SetupOutcome.Cancelled, _, _, _) => ("已取消", "沒有進行任何變更"),
            (_, false, true, _) => ("更新未完成", "更新失敗"),
            (_, false, false, true) => ("重新安裝未完成", "重新安裝失敗"),
            (_, false, false, false) => ("安裝未完成", "安裝失敗"),
            (_, true, _, _) => ("解除安裝未完成", "解除安裝失敗"),
        };
        bool succeeded = outcome.Outcome == SetupOutcome.Succeeded;
        DoneMarkHost.Visibility = succeeded ? Visibility.Visible : Visibility.Collapsed;
        DoneBadge.Visibility = succeeded ? Visibility.Collapsed : Visibility.Visible;
        if (!succeeded)
        {
            bool cancelled = outcome.Outcome == SetupOutcome.Cancelled;
            DoneIcon.Glyph = cancelled ? "info" : "warn";
            DoneCircle.Background = Motion.Resource(cancelled ? "SjFillControlBrush" : "SjStatusErrorTintBrush");
            DoneIcon.Foreground = Motion.Resource(cancelled ? "SjText2Brush" : "SjStatusErrorBrush");
        }
        DoneHint.Text = succeeded && !uninstalling && status?.Installed == true
            ? "第一次升級到支援即時交接的版本時，請將已開啟且使用輕羽注音的 App 重開一次。之後更新時，輕羽會在輸入法空閒時自動切換。"
            : "";
        DoneHint.Visibility = DoneHint.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        // On clean success, avoid repeating the generic summary line when no extra notes or errors exist.
        string details = outcome.Message?.Trim() ?? "";
        DoneText.Text = details;
        DoneText.Visibility = details.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        DoneCard.Visibility = DoneHint.Text.Length > 0 || details.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        Show(Page.Done);
        if (succeeded)
        {
            DoneMarkHost.Children.Clear();
            var mark = new FinishMark();
            DoneMarkHost.Children.Add(mark);
            var timeline = new Choreography(ElementCompositionPreview.GetElementVisual(DoneMarkHost).Compositor, 2100);
            mark.Play(timeline, 40);
            timeline.Then(() => { });
        }
    }

    private void OpenSettings()
    {
        try
        {
            string target = status?.Target ?? "";
            string relative = File.ReadAllText(Path.Combine(target, "ui-path.txt")).Trim();
            string settings = Path.Combine(target, relative);
            // A setup window run as administrator hands the path to the desktop's Explorer, which opens it as the signed-in user.
            var start = QuickSetupGate.Elevated()
                ? new ProcessStartInfo(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "explorer.exe"), $"\"{settings}\"")
                : new ProcessStartInfo(settings);
            start.UseShellExecute = false; start.WorkingDirectory = target;
            Process.Start(start)?.Dispose();
            Close();
        }
        catch (Exception error)
        {
            DoneText.Text = result?.Message + "\n\n設定程式未能開啟：" + error.Message;
            DoneText.Visibility = Visibility.Visible;
            DoneCard.Visibility = Visibility.Visible;
        }
    }
}
