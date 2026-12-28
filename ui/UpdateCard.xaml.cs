using System.Diagnostics;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Shanjie_UI.Controls;
using Shanjie_UI.Setup;
using Windows.Foundation;

namespace Shanjie_UI;

/// <summary>螢幕右下角的更新卡片：涵蓋新版通知、原地變形下載、套用更新與更新後的新功能開關，高度隨內容調整。</summary>
public sealed partial class UpdateCard : UserControl
{
    const double CardWidth = 344, MinCardHeight = 88, MaxCardHeight = 420;
    static readonly TimeSpan NoticeLifetime = TimeSpan.FromMinutes(1);
    static readonly TimeSpan PlainDoneLifetime = TimeSpan.FromSeconds(15);
    readonly Microsoft.UI.Dispatching.DispatcherQueueTimer timer;
    readonly EventWaitHandle? started;
    readonly RegisteredWaitHandle? startedWait;
    UpdateRelease? release;
    UpdateService? service;
    bool ownsService;
    CancellationTokenSource? downloadCts;
    Action? onRetry, handedOff;
    bool closed, downloading;
    string upgradeNotes = "";
    bool busy;

    /// <summary>背景通知模式（--check-update）；可原地展開下載，也可點「查看內容」開啟完整更新視窗。</summary>
    /// <param name="startedEvent">只給驗證用的事件名稱，不碰使用者正在顯示的卡片。</param>
    internal UpdateCard(UpdateRelease release, string startedEvent = UpdateService.UpdateStartedEvent)
        : this("輕羽注音有新版本", 138)
    {
        this.release = release;
        timer.Interval = NoticeLifetime;
        Loaded += (_, _) => { if (NoticePane.Visibility == Visibility.Visible) timer.Start(); };
        started = new EventWaitHandle(false, EventResetMode.ManualReset, startedEvent);
        startedWait = ThreadPool.RegisterWaitForSingleObject(started, (_, _) => DispatcherQueue.TryEnqueue(() =>
        {
            if (!closed && !downloading && NoticePane.Visibility == Visibility.Visible && started.WaitOne(0)) Host.Close();
        }), null, Timeout.Infinite, true);
        ShowNotice(release);
    }

    UpdateCard(string title, double height = 102)
    {
        InitializeComponent();
        Root.RequestedTheme = SavedTheme();
        Host = new Glass.GlassWindow(this, title, CardWidth, height, resizable: false, notification: true);
        timer = DispatcherQueue.CreateTimer();
        timer.IsRepeating = false;
        timer.Tick += (_, _) => { if (!closed && !downloading && !busy) Host.Close(); };
        Host.CanClose = CanDismiss;
        Loaded += (_, _) => FitHeight();
        Host.Closed += (_, _) => Cleanup();
    }

    /// <summary>工作列右鍵「檢查更新…」：立刻在右下角開啟卡片顯示檢查進度，有新版就原地變形通知，已是最新片刻後自動關閉。</summary>
    internal static UpdateCard ForManualCheck()
    {
        var card = new UpdateCard("檢查更新");
        card.ShowChecking();
        return card;
    }

    /// <summary>設定頁或更新視窗按下「下載並更新」後，由這張右下角卡片接手下載進度。</summary>
    internal static UpdateCard ForService(UpdateService service, Action handedOff)
    {
        var card = new UpdateCard("輕羽注音更新") { service = service, handedOff = handedOff };
        service.Changed += card.OnServiceChanged;
        card.ShowApplying("正在下載更新", "", true, 0);
        return card;
    }

    /// <summary>單檔安裝程式以 --setup --auto-update 啟動：直接在右下角跑更新，完成後原地切換為完成卡與新功能開關。</summary>
    internal static UpdateCard ForAutoUpdate()
    {
        var card = new UpdateCard("正在更新輕羽注音");
        card.ShowApplying("正在更新", "", indeterminate: true, value: 0);
        return card;
    }

    /// <summary>手動執行安裝檔覆蓋更新成功後，關閉安裝視窗並由這張右下角完成卡收尾。</summary>
    internal static UpdateCard ForCompleted(SetupStatus status, SetupResult outcome)
    {
        var card = new UpdateCard("輕羽注音已更新");
        card.ShowCompleted(status, outcome);
        return card;
    }

    internal Glass.GlassWindow Host { get; }
    internal FrameworkElement CaptureElement => Root;
    internal void SetThemeForVerification(ElementTheme theme) => Root.RequestedTheme = theme;

    /// <summary>設定程式的主題（0 跟隨系統、1 淺色、2 深色）；卡片不載入整份設定。</summary>
    internal static ElementTheme SavedTheme()
    {
        try
        {
            foreach (string line in File.ReadLines(Models.ProfileStore.Path))
                if (line.StartsWith("theme=") && int.TryParse(line[6..], out int value) && value is 1 or 2) return (ElementTheme)value;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        return ElementTheme.Default;
    }

    void Cleanup()
    {
        closed = true;
        timer.Stop();
        startedWait?.Unregister(null);
        started?.Dispose();
        if (service is not null) service.Changed -= OnServiceChanged;
        downloadCts?.Cancel();
        if (ownsService) service?.Dispose();
    }

    static string Size(long bytes) => $"{bytes / 1024.0 / 1024:0.#} MB";

    void SwitchPane(StackPanel active)
    {
        foreach (var pane in new[] { NoticePane, ProgressPane, DonePane, FailedPane })
            pane.Visibility = pane == active ? Visibility.Visible : Visibility.Collapsed;
        FitHeight();
    }

    void FitHeight()
    {
        Root.Measure(new Size(CardWidth, double.PositiveInfinity));
        double height = Math.Clamp(Math.Ceiling(Root.DesiredSize.Height), MinCardHeight, MaxCardHeight);
        Host.Fit(height);
    }

    void ShowNotice(UpdateRelease r)
    {
        busy = false;
        timer.Stop();
        TitleText.Text = "輕羽注音有新版本";
        InlineMetaText.Visibility = Visibility.Collapsed;
        CloseButton.Visibility = Visibility.Visible;
        VersionText.Text = $"{r.Label} {r.Version}";
        DetailText.Text = $"{Size(r.SizeBytes)} · {r.PublishedAt.LocalDateTime:M 月 d 日}發布";
        SwitchPane(NoticePane);
    }

    void ShowChecking()
    {
        busy = false;
        timer.Stop();
        TitleText.Text = "正在檢查更新";
        InlineMetaText.Visibility = Visibility.Collapsed;
        CloseButton.Visibility = Visibility.Visible;
        Progress.IsIndeterminate = true;
        Progress.Value = 0;
        ProgressSubText.Text = "";
        ProgressPctText.Text = "";
        SwitchPane(ProgressPane);
    }

    internal async Task RunManualCheckAsync()
    {
        if (closed) return;
        ShowChecking();
        downloadCts?.Cancel();
        var cancel = new CancellationTokenSource();
        downloadCts = cancel;
        if (service is null)
        {
            service = new UpdateService(UpdateService.RunningVersion(), UpdateService.DataFolder());
            ownsService = true;
            service.Changed += OnServiceChanged;
        }
        onRetry = () => _ = RunManualCheckAsync();
        try
        {
            await service.CheckAsync(cancel.Token);
            if (closed || cancel.Token.IsCancellationRequested) return;
            if (service.State == UpdateState.Available && service.Latest is { } latest)
            {
                release = latest;
                ShowNotice(latest);
            }
            else if (service.State == UpdateState.UpToDate)
            {
                ShowUpToDate(service.CurrentVersion);
            }
            else
            {
                ShowFailed(service.Error ?? "稍後再試。", () => _ = RunManualCheckAsync());
            }
        }
        finally
        {
            if (ReferenceEquals(downloadCts, cancel)) downloadCts = null;
            cancel.Dispose();
        }
    }

    void ShowUpToDate(string currentVersion)
    {
        busy = false;
        timer.Stop();
        TitleText.Text = "已是最新版本";
        InlineMetaText.Visibility = Visibility.Collapsed;
        CloseButton.Visibility = Visibility.Visible;
        FeaturesPanel.Children.Clear();
        FeaturesScroll.Visibility = Visibility.Collapsed;
        InUseText.Text = currentVersion;
        InUseText.Visibility = Visibility.Visible;
        ToolTipService.SetToolTip(InUseText, null);
        upgradeNotes = "";
        NotesButton.Visibility = Visibility.Collapsed;
        SwitchPane(DonePane);
        timer.Interval = TimeSpan.FromSeconds(10);
        timer.Start();
    }

    void ShowApplying(string title, string sub, bool indeterminate, double value)
    {
        busy = true;
        timer.Stop();
        TitleText.Text = title;
        InlineMetaText.Visibility = Visibility.Collapsed;
        CloseButton.Visibility = Visibility.Collapsed;
        Progress.IsIndeterminate = indeterminate;
        Progress.Value = value;
        ProgressSubText.Text = sub;
        ProgressPctText.Text = "";
        SwitchPane(ProgressPane);
    }

    internal async Task RunAutoUpdateAsync(bool retry = false)
    {
        // 接手下載程序的具名物件，安裝結束前其他視窗不能再啟動一次。
        if (closed || retry && busy) return;
        using var session = UpdateService.OpenSession(UpdateService.UpdateStartedEvent, out bool first);
        if (retry && !first)
        {
            ShowFailed("另一個視窗正在更新，請等更新結束後再試", RetryInstall);
            return;
        }
        ShowApplying("正在更新", "", indeterminate: true, value: 0);
        SetupStatus status;
        try { status = await SetupRunner.Status(); }
        catch (Exception error)
        {
            ShowFailed(error.Message, RetryInstall);
            return;
        }
        string version = status.PackageVersion;
        ShowApplying("正在更新", version, indeterminate: true, value: 0);
        SetupResult outcome;
        try
        {
            outcome = await SetupRunner.InstallWithModels(
                percent => DispatcherQueue.TryEnqueue(() => { if (busy) ShowApplying("正在更新", version, indeterminate: false, value: percent * 0.15); }),
                () => DispatcherQueue.TryEnqueue(() => { if (busy) ShowApplying("正在更新", version, indeterminate: false, value: 15); }),
                () => DispatcherQueue.TryEnqueue(() => { if (busy) ShowApplying(QuickSetupGate.Elevated() ? "正在更新" : "等待 Windows 授權", version, indeterminate: true, value: 40); }),
                item => DispatcherQueue.TryEnqueue(() => ApplySetupEvent(version, item)));
        }
        catch (Exception error)
        {
            outcome = new(SetupOutcome.Failed, error.Message);
        }
        if (outcome.Outcome == SetupOutcome.Succeeded) ShowCompleted(status, outcome);
        else if (outcome.Outcome == SetupOutcome.Cancelled) { busy = false; Host.Close(); }
        else ShowFailed(outcome.Message, RetryInstall);
    }

    void RetryInstall() => _ = RunAutoUpdateAsync(retry: true);

    void ApplySetupEvent(string version, SetupEvent item)
    {
        // 遲到的背景排程事件不得覆蓋已完成或已失敗的畫面。
        if (!busy || item.Stage == "Result") return;
        if (item.Stage == SetupStages.Download && item.Done is { } done && item.Total is > 0)
        {
            double pct = 15 + Math.Clamp((double)done / item.Total.Value, 0, 1) * 25;
            ShowApplying("正在更新", $"{version} · {done} / {item.Total} MB", indeterminate: false, value: pct);
            return;
        }
        if (item.Stage == "Rollback") { ShowApplying("正在復原", version, indeterminate: true, value: 0); return; }
        ShowApplying("正在更新", version, indeterminate: true, value: 60);
    }

    internal void ShowCompleted(SetupStatus status, SetupResult outcome)
    {
        busy = false;
        timer.Stop();
        TitleText.Text = $"已更新至 {status.PackageVersion}";
        InlineMetaText.Visibility = Visibility.Collapsed;
        CloseButton.Visibility = Visibility.Visible;

        FeaturesPanel.Children.Clear();
        var features = UpgradeFeatures.Between(status.InstalledVersion, status.PackageVersion);
        foreach (var feature in features) FeaturesPanel.Children.Add(BuildFeatureRow(feature));
        FeaturesScroll.Visibility = features.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

        if (outcome.InUse.Count > 0)
        {
            InUseText.Text = SetupRunner.FormatInUseHint(outcome.InUse, false);
            InUseText.Visibility = Visibility.Visible;
            ToolTipService.SetToolTip(InUseText, outcome.InUse.Count > 2 ? string.Join("\n", outcome.InUse) : null);
        }
        else
        {
            InUseText.Text = "";
            InUseText.Visibility = Visibility.Collapsed;
            ToolTipService.SetToolTip(InUseText, null);
        }

        upgradeNotes = UpgradeNotes.Read(status);
        NotesButton.Visibility = upgradeNotes.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        SwitchPane(DonePane);
        // 沒有新功能開關也沒有舊版程式提醒時，顯示片刻後自動關閉，不強迫使用者手動按完成。
        if (features.Count == 0 && outcome.InUse.Count == 0)
        {
            timer.Interval = PlainDoneLifetime;
            timer.Start();
        }
    }

    Grid BuildFeatureRow(UpgradeFeature feature)
    {
        var row = new Grid { ColumnSpacing = 12, Padding = new Thickness(0, 4, 0, 4) };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var labels = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        labels.Children.Add(new TextBlock { Text = feature.Title, FontSize = 12.5, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, Foreground = Motion.Resource("SjText1Brush"), TextWrapping = TextWrapping.Wrap });
        labels.Children.Add(new TextBlock { Text = feature.Description, FontSize = 11.5, Foreground = Motion.Resource("SjText2Brush"), TextWrapping = TextWrapping.Wrap });

        var toggle = new Controls.Switch { IsOn = UpgradeFeatures.Read(feature), VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(toggle, feature.Title);
        toggle.RegisterPropertyChangedCallback(Controls.Switch.IsOnProperty, (_, _) => UpgradeFeatures.Apply(feature, toggle.IsOn));
        Grid.SetColumn(toggle, 1);

        row.Children.Add(labels);
        row.Children.Add(toggle);
        return row;
    }

    void ShowFailed(string message, Action? retry = null)
    {
        busy = false;
        onRetry = retry;
        TitleText.Text = "更新未完成";
        InlineMetaText.Visibility = Visibility.Collapsed;
        CloseButton.Visibility = Visibility.Visible;
        ErrorText.Text = string.IsNullOrWhiteSpace(message) ? "稍後再試。" : message;
        RetryButton.Visibility = retry is not null ? Visibility.Visible : Visibility.Collapsed;
        SwitchPane(FailedPane);
    }

    void OnServiceChanged(object? sender, EventArgs args) => DispatcherQueue.TryEnqueue(RenderService);

    void RenderService()
    {
        if (closed || service is not { } u) return;
        var latest = u.Latest;
        switch (u.State)
        {
            case UpdateState.Downloading:
                busy = false;
                TitleText.Text = "正在下載更新";
                InlineMetaText.Text = latest is not null ? $"{Size(u.DownloadedBytes)} / {Size(latest.SizeBytes)}" : "";
                InlineMetaText.Visibility = InlineMetaText.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
                CloseButton.Visibility = Visibility.Visible;
                Progress.IsIndeterminate = false;
                Progress.Value = u.DownloadProgress * 100;
                ProgressSubText.Text = latest is not null ? $"{latest.Label} {latest.Version}" : "";
                ProgressPctText.Text = $"{u.DownloadProgress:P0}";
                SwitchPane(ProgressPane);
                break;
            case UpdateState.Ready or UpdateState.Installing:
                ShowApplying("正在更新", latest is not null ? $"{latest.Label} {latest.Version}" : "", indeterminate: true, value: 100);
                break;
            case UpdateState.Failed:
                ShowFailed(u.Error ?? "稍後再試。", onRetry);
                break;
        }
    }

    void StartFromNotice(object sender, RoutedEventArgs args)
    {
        if (closed || downloading || release is null) return;
        timer.Stop();
        if (service is null)
        {
            service = new UpdateService(UpdateService.RunningVersion(), UpdateService.DataFolder());
            ownsService = true;
            service.UseRelease(release);
            service.Changed += OnServiceChanged;
        }
        StartDownload();
    }

    internal void StartDownload()
    {
        if (closed || downloading || service is not { } u) return;
        downloading = true;
        timer.Stop();
        onRetry = StartDownload;
        downloadCts = new CancellationTokenSource();
        _ = RunDownload(u, downloadCts);
    }

    async Task RunDownload(UpdateService u, CancellationTokenSource cancel)
    {
        try
        {
            bool opened = await u.DownloadAndInstallAsync(cancel.Token);
            if (closed) return;
            if (opened)
            {
                handedOff?.Invoke();
                Host.Close();
            }
            else if (u.State == UpdateState.Available)
            {
                if (release is not null) { ShowNotice(release); timer.Start(); }
                else Host.Close();
            }
            else RenderService();
        }
        finally
        {
            downloading = false;
            downloadCts = null;
            cancel.Dispose();
        }
    }

    bool CanDismiss()
    {
        if (!downloading) return !busy;
        if (service?.State == UpdateState.Downloading) downloadCts?.Cancel();
        return false;
    }

    void Dismiss(object sender, RoutedEventArgs args)
    {
        if (CanDismiss()) Host.Close();
    }

    void Retry(object sender, RoutedEventArgs args) => onRetry?.Invoke();

    void OpenDetails(object sender, RoutedEventArgs args)
    {
        if (closed || downloading) return;
        timer.Stop();
        try { Process.Start(new ProcessStartInfo(Environment.ProcessPath!, "--update") { UseShellExecute = false })?.Dispose(); }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or InvalidOperationException)
        {
            StartupDiagnostics.Write(e, "update-details");
            ShowFailed("無法開啟更新視窗", () => OpenDetails(sender, args));
            return;
        }
        Host.Close();
    }

    async void ShowNotes(object sender, RoutedEventArgs args)
    {
        if (upgradeNotes.Length == 0) return;
        timer.Stop();
        var content = new ReleaseNotesView();
        content.Show(upgradeNotes);
        await new DialogWindow("這次更新了什麼", content) { CloseButtonText = "關閉" }
            .ShowAsync(Host, Root.ActualTheme);
    }
}
