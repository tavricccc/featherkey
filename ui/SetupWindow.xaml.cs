using System.Diagnostics;
using System.Numerics;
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
    private readonly List<SetupStep> steps = [];
    private SetupStatus? status;
    private SetupResult? result;
    private Page page;
    private bool running;
    private bool updating;
    private double progressFloor;
    private string? lastStepLabel;

    public SetupWindow(bool uninstall)
    {
        uninstalling = uninstall;
        InitializeComponent();
        string title = uninstall ? "解除安裝輕羽注音" : "安裝輕羽注音";
        Host = new Glass.GlassWindow(this, title, 460, uninstall ? 500 : 440, resizable: false);
        TitleText.Text = title;
        Host.SetCaption(AppTitleBar);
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
        progressFloor = 0;
        lastStepLabel = null;
    }

    private bool IsUpgrade => updating || (status?.Installed == true && status.InstalledVersion != status.PackageVersion);
    private bool IsReinstall => !updating && status?.Installed == true && status.InstalledVersion == status.PackageVersion;
    private string ActiveProgressTitle => uninstalling ? "正在解除安裝" : IsUpgrade ? "正在更新" : IsReinstall ? "正在重新安裝" : "正在安裝";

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
        VersionText.Visibility = Visibility.Visible;
        if (upgrade)
        {
            string transition = $"{value.InstalledVersion} → {value.PackageVersion}";
            VersionText.Text = transition.Length > 36 ? $"更新至 {value.PackageVersion}" : transition;
        }
        else
        {
            VersionText.Text = $"版本 {value.PackageVersion}";
        }
        WelcomeNote.Text = value.Installed ? "詞庫、學習與設定都會保留" : "";
        WelcomeNote.Visibility = value.Installed ? Visibility.Visible : Visibility.Collapsed;
        if (page == Page.Welcome) PrimaryButton.Content = InstallActionLabel();
        PrimaryButton.IsEnabled = true;
    }

    private string InstallActionLabel() => IsUpgrade ? "更新" : IsReinstall ? "重新安裝" : "安裝";
    private string UninstallActionLabel() => DataChoice.SelectedIndex == 1 ? "解除安裝並刪除資料" : "解除安裝";
    private void DataChoiceChanged(object sender, SelectionChangedEventArgs args)
    {
        if (page == Page.Uninstall) PrimaryButton.Content = UninstallActionLabel();
    }

    internal void Show(Page next)
    {
        page = next;
        foreach (var (panel, which) in new (StackPanel, Page)[] { (WelcomePage, Page.Welcome), (UninstallPage, Page.Uninstall), (ProgressPage, Page.Progress), (DonePage, Page.Done) })
            panel.Visibility = which == next ? Visibility.Visible : Visibility.Collapsed;
        Hero.Visibility = next == Page.Done ? Visibility.Collapsed : Visibility.Visible;
        if (next != Page.Done)
        {
            DoneMarkHost.Visibility = Visibility.Collapsed;
            DoneBadge.Visibility = Visibility.Collapsed;
        }
        bool opensSettings = next == Page.Done && !uninstalling && result?.Outcome == SetupOutcome.Succeeded;
        SecondaryButton.Content = next == Page.Done ? "關閉" : "取消";
        SecondaryButton.Visibility = next is Page.Uninstall || opensSettings ? Visibility.Visible : Visibility.Collapsed;
        PrimaryButton.Visibility = next == Page.Progress ? Visibility.Collapsed : Visibility.Visible;
        PrimaryButton.Content = next switch
        {
            Page.Welcome => InstallActionLabel(),
            Page.Uninstall => UninstallActionLabel(),
            _ => opensSettings ? "開啟設定" : "關閉",
        };
        PrimaryButton.IsEnabled = next != Page.Welcome || status is not null;
        CloseButton.IsEnabled = next != Page.Progress;
        AnimateIn(next);
        MoveFocus(next);
    }

    private void AnimateIn(Page next)
    {
        UIElement[] elements = next switch
        {
            Page.Welcome => [WelcomeTitle, VersionText, WelcomeNote],
            Page.Uninstall => [UninstallTitle, DataChoice],
            Page.Progress => [ProgressTitle, Progress, ProgressText],
            Page.Done => [DoneTitle, DoneSummary, DoneHint, DoneCard],
            _ => [],
        };
        var visible = elements.Where(e => e.Visibility == Visibility.Visible).ToArray();
        if (visible.Length == 0) return;
        var timeline = new Choreography(ElementCompositionPreview.GetElementVisual(Root).Compositor, 420);
        for (int i = 0; i < visible.Length; i++)
            timeline.Enter(visible[i], new Vector3(0, 8, 0), i * 40, Motion.Slow);
        timeline.Then(() => { });
    }

    private void MoveFocus(Page next)
    {
        if (next == Page.Uninstall) DataChoice.Focus(FocusState.Programmatic);
        else if (PrimaryButton.Visibility == Visibility.Visible && PrimaryButton.IsEnabled) PrimaryButton.Focus(FocusState.Programmatic);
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
    /// settings after the finish animation when no programs hold old files; otherwise stay on the done page.</summary>
    internal async Task InstallUpdate()
    {
        if (status is null) return;
        updating = true;
        await Execute(() => InstallWithModels());
    }

    /// <summary>Downloads the built-in models the package leaves out and the current install lacks, then installs.
    /// The online installer carries none; an update usually needs none, since unchanged files are reused.</summary>
    private async Task<SetupResult> InstallWithModels()
    {
        await BundleExtraction.WaitReady(ShowExtraction);
        SetProgress(15);
        ProgressText.Text = "正在檢查所需模型";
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
        SetProgress(40);
        ShowAuthorization();
        var outcome = await SetupRunner.Install(Apply, needed.Count > 0 ? ModelCatalog.AssetsFolder : null);
        // Installed now; the copies under the user's folder are no longer needed.
        if (outcome.Outcome == SetupOutcome.Succeeded)
            foreach (var model in needed) { try { File.Delete(Path.Combine(ModelCatalog.AssetsFolder, model.Sha256)); } catch (IOException) { } catch (UnauthorizedAccessException) { } }
        return outcome;
    }

    private void ShowAuthorization()
    {
        if (QuickSetupGate.Elevated())
        {
            ProgressTitle.Text = ActiveProgressTitle;
            Progress.Opacity = 1;
            ProgressText.Text = uninstalling ? "準備解除安裝" : "準備安裝環境";
            return;
        }
        ProgressTitle.Text = "等待 Windows 授權";
        Progress.IsIndeterminate = false;
        Progress.Opacity = 0.4;
        ProgressText.Text = "請在權限視窗按「是」。沒看到的話，點工作列上閃爍的圖示。";
    }

    private async Task Execute(Func<Task<SetupResult>> operation)
    {
        running = true;
        ResetSteps();
        ProgressTitle.Text = ActiveProgressTitle;
        Progress.IsIndeterminate = false;
        Progress.Opacity = 1;
        Progress.Value = 0;
        ProgressText.Text = "";
        Show(Page.Progress);
        if (uninstalling) ShowAuthorization();
        SetupResult outcome;
        try { outcome = await operation(); }
        catch (Exception error) { outcome = new(SetupOutcome.Failed, error.Message); }
        finally { running = false; }
        Finish(outcome);
        if (!uninstalling && outcome.Outcome == SetupOutcome.Succeeded && status is { Installed: true })
        {
            string notes = UpgradeNotes.Read(status);
            if (notes.Length == 0) return;
            var content = new ReleaseNotesView();
            content.Show(notes);
            await new DialogWindow("這次更新了什麼", content) { CloseButtonText = "關閉" }
                .ShowAsync(Host, Root.ActualTheme);
        }
    }

    private void SetProgress(double value)
    {
        progressFloor = Math.Max(progressFloor, Math.Clamp(value, 0, 100));
        Progress.IsIndeterminate = false;
        Progress.Value = progressFloor;
    }

    /// <summary>The single-file installer is still writing the models and data (0–15% of overall bar).</summary>
    private void ShowExtraction(double percent)
    {
        ProgressTitle.Text = ActiveProgressTitle;
        Progress.Opacity = 1;
        ProgressText.Text = "解開安裝檔案";
        SetProgress(percent * 0.15);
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
        if (item.Stage == "Rollback")
        {
            ProgressTitle.Text = "正在復原";
            Progress.Opacity = 0.6;
            ProgressText.Text = step.Label;
            return;
        }
        if (step.State == StepState.Failed)
        {
            lastStepLabel = step.Label;
            return;
        }
        if (step.State == StepState.Running)
        {
            lastStepLabel = step.Label;
            ProgressTitle.Text = ActiveProgressTitle;
            Progress.Opacity = 1;
            bool counted = item.Done is { } done && item.Total is > 0;
            double sub = counted ? Math.Clamp((double)item.Done!.Value / item.Total!.Value, 0, 1) : 0;
            if (item.Stage == SetupStages.Download)
            {
                ProgressText.Text = counted ? $"{step.Label}　{item.Done} / {item.Total} MB" : step.Label;
                SetProgress(15 + sub * 25);
            }
            else
            {
                ProgressText.Text = step.Label;
                SetProgress(InstallStepProgress(sub));
            }
        }
        else if (step.State == StepState.Succeeded)
        {
            if (item.Stage == SetupStages.Download) SetProgress(40);
            else SetProgress(InstallStepProgress(0));
        }
    }

    private double InstallStepProgress(double subFraction)
    {
        var installSteps = steps.Where(s => s.Stage != SetupStages.Download && s.Stage != "Rollback").ToList();
        if (installSteps.Count == 0) return 100;
        int done = installSteps.Count(s => s.State == StepState.Succeeded);
        double ratio = Math.Clamp((done + subFraction) / installSteps.Count, 0, 1);
        double start = uninstalling ? 0 : 40;
        return start + ratio * (100 - start);
    }

    private static string FormatInUseHint(IReadOnlyList<string> programs, bool uninstalled)
    {
        string list = programs.Count switch
        {
            1 => programs[0],
            2 => $"{programs[0]}、{programs[1]}",
            _ => $"{programs[0]}、{programs[1]} 等 {programs.Count} 個程式",
        };
        return uninstalled
            ? $"{list}還在使用輕羽注音。關閉後，剩下的檔案會在下次登入或重新開機時刪除。"
            : $"{list}還在用舊版。閒置時會自動切換，沒換就重開一次。";
    }

    internal void Finish(SetupResult outcome)
    {
        result = outcome;
        // A stopped run leaves its current step unfinished; show where it ended.
        foreach (var step in steps.Where(s => s.State == StepState.Running))
        {
            if (outcome.Outcome != SetupOutcome.Succeeded) lastStepLabel ??= step.Label;
            step.State = outcome.Outcome == SetupOutcome.Succeeded ? StepState.Succeeded : StepState.Failed;
        }
        bool upgrade = IsUpgrade, reinstall = IsReinstall;
        string version = status?.PackageVersion ?? "";
        string failedAt = lastStepLabel is { Length: > 0 } ? $"停在「{lastStepLabel}」" : "";
        (DoneTitle.Text, DoneSummary.Text) = (outcome.Outcome, uninstalling, upgrade, reinstall) switch
        {
            (SetupOutcome.Succeeded, false, true, _) => ("更新完成", version),
            (SetupOutcome.Succeeded, false, false, true) => ("重新安裝完成", version),
            (SetupOutcome.Succeeded, false, false, false) => ("安裝完成", "按 Win＋空白鍵切換到輕羽注音"),
            (SetupOutcome.Succeeded, true, _, _) => ("已解除安裝", ""),
            (SetupOutcome.Cancelled, _, _, _) => ("已取消", "沒有進行任何變更"),
            (_, false, true, _) => ("更新未完成", failedAt),
            (_, false, false, true) => ("重新安裝未完成", failedAt),
            (_, false, false, false) => ("安裝未完成", failedAt),
            (_, true, _, _) => ("解除安裝未完成", failedAt),
        };
        DoneSummary.Visibility = DoneSummary.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;

        bool celebrate = outcome.Outcome == SetupOutcome.Succeeded && !uninstalling;
        DoneMarkHost.Visibility = celebrate ? Visibility.Visible : Visibility.Collapsed;
        DoneBadge.Visibility = celebrate ? Visibility.Collapsed : Visibility.Visible;
        if (!celebrate)
        {
            bool failed = outcome.Outcome == SetupOutcome.Failed;
            bool highContrast = Motion.HighContrast;
            DoneIcon.Glyph = outcome.Outcome switch { SetupOutcome.Succeeded => "check", SetupOutcome.Cancelled => "info", _ => "warn" };
            DoneCircle.Background = Motion.Resource(failed && !highContrast ? "SjStatusErrorTintBrush" : "SjFillControlBrush");
            DoneIcon.Foreground = Motion.Resource(failed && !highContrast ? "SjStatusErrorBrush" : "SjText1Brush");
        }

        if (outcome.Outcome == SetupOutcome.Succeeded && outcome.InUse.Count > 0)
        {
            DoneHint.Text = FormatInUseHint(outcome.InUse, uninstalling);
            DoneHint.Visibility = Visibility.Visible;
            ToolTipService.SetToolTip(DoneHint, outcome.InUse.Count > 2 ? string.Join("\n", outcome.InUse) : null);
        }
        else
        {
            DoneHint.Text = "";
            DoneHint.Visibility = Visibility.Collapsed;
            ToolTipService.SetToolTip(DoneHint, null);
        }

        string details = outcome.Outcome == SetupOutcome.Failed
            ? (outcome.Message?.Trim() ?? "")
            : outcome.Outcome == SetupOutcome.Succeeded
                ? outcome.Warnings.Trim()
                : "";
        DoneText.Text = details;
        DoneCard.Visibility = details.Length > 0 ? Visibility.Visible : Visibility.Collapsed;

        Show(Page.Done);
        if (celebrate)
        {
            DoneMarkHost.Children.Clear();
            var mark = new FinishMark();
            DoneMarkHost.Children.Add(mark);
            bool autoOpen = updating && outcome.InUse.Count == 0 && details.Length == 0;
            var timeline = new Choreography(ElementCompositionPreview.GetElementVisual(DoneMarkHost).Compositor, 1800);
            mark.Play(timeline, 40);
            timeline.Then(() => { if (autoOpen) OpenSettings(); });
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
            DoneText.Text = "設定程式未能開啟：" + error.Message;
            DoneCard.Visibility = Visibility.Visible;
        }
    }
}
