using Microsoft.UI.Xaml;
using Shanjie_UI.Setup;
namespace Shanjie_UI;

/// <summary>
/// 檢查更新的獨立視窗，沿用與安裝視窗相同的置中舞台：查詢結果、完整更新說明、下載進度與重試都在這裡。
/// 檢查與下載由設定程式（<see cref="MainWindow"/>）執行，這裡只顯示狀態並把按鈕轉給它。
/// </summary>
public sealed partial class UpdateWindow : Microsoft.UI.Xaml.Controls.UserControl
{
    readonly UpdateService updates;
    readonly Action check, install, cancel;
    string? shownNotes;

    internal UpdateWindow(UpdateService updates, Action check, Action install, Action cancel)
    {
        this.updates = updates; this.check = check; this.install = install; this.cancel = cancel;
        InitializeComponent();
        Root.RequestedTheme = UpdateCard.SavedTheme();
        Host = new Glass.GlassWindow(this, "輕羽注音更新", 460, 580, resizable: false);
        Host.SetCaption(AppTitleBar);
        // 更新程式啟動中不能關：關掉就看不到它是否開啟成功。
        Host.CanClose = () => updates.State != UpdateState.Installing;
        updates.Changed += Changed;
        Host.Closed += (_, _) => updates.Changed -= Changed;
        Render();
    }

    internal Glass.GlassWindow Host { get; }
    internal event EventHandler? Closed { add => Host.Closed += value; remove => Host.Closed -= value; }

    void Changed(object? sender, EventArgs args) => DispatcherQueue.TryEnqueue(Render);

    static string Size(long bytes) => $"{bytes / 1024.0 / 1024:0.#} MB";
    static string ReleaseName(UpdateRelease r) => $"{r.Label} {r.Version}";

    void Render()
    {
        var u = updates; var latest = u.Latest;
        bool offer = latest is not null && u.State is UpdateState.Available or UpdateState.Ready or UpdateState.Failed;
        bool notes = latest is not null && u.State is UpdateState.Available or UpdateState.Ready or UpdateState.Downloading or UpdateState.Installing or UpdateState.Failed;
        TitleText.Text = u.State switch
        {
            UpdateState.Idle or UpdateState.Checking => "正在檢查更新",
            UpdateState.UpToDate => "已是最新版本",
            UpdateState.Downloading => "正在下載更新",
            UpdateState.Installing => "正在開啟更新程式",
            UpdateState.Failed => "更新未完成",
            _ when latest is not null => "有新版本",
            _ => "檢查更新",
        };
        StatusText.Text = u.State switch
        {
            UpdateState.Idle or UpdateState.Checking or UpdateState.Installing => "",
            UpdateState.UpToDate => u.CurrentVersion,
            UpdateState.Available or UpdateState.Ready when latest is not null => FormatTransition(u.CurrentVersion, latest.Version),
            UpdateState.Downloading when latest is not null => $"{Size(u.DownloadedBytes)} / {Size(latest.SizeBytes)}",
            UpdateState.Downloading => "",
            UpdateState.Failed => u.Error ?? "稍後再試。",
            _ => "",
        };
        StatusText.Visibility = StatusText.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;

        MetaText.Text = u.State is UpdateState.Available or UpdateState.Ready && latest is not null
            ? $"{Size(latest.SizeBytes)} · {latest.PublishedAt.LocalDateTime:M 月 d 日}"
            : "";
        MetaText.Visibility = MetaText.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;

        Progress.Visibility = u.State is UpdateState.Idle or UpdateState.Checking or UpdateState.Downloading or UpdateState.Installing ? Visibility.Visible : Visibility.Collapsed;
        Progress.IsIndeterminate = u.State is not UpdateState.Downloading;
        Progress.Value = u.DownloadProgress;
        var other = u.Choices.FirstOrDefault(c => c != latest);
        SwitchLink.Visibility = other is not null && offer ? Visibility.Visible : Visibility.Collapsed;
        SwitchLink.Content = other is null ? "" : $"改選{ReleaseName(other)}";

        string shown = notes ? latest!.Notes : "";
        if (shown != shownNotes) { shownNotes = shown; Notes.Show(shown); }
        bool hasNotes = !Notes.IsEmpty;
        NotesCard.Visibility = hasNotes ? Visibility.Visible : Visibility.Collapsed;
        HeaderRow.Height = hasNotes ? GridLength.Auto : new GridLength(1, GridUnitType.Star);
        NotesRow.Height = hasNotes ? new GridLength(1, GridUnitType.Star) : new GridLength(0);

        bool showPageLink = u.State is not (UpdateState.Idle or UpdateState.Checking or UpdateState.Installing);
        PageLink.Visibility = showPageLink ? Visibility.Visible : Visibility.Collapsed;
        ActionBar.HorizontalAlignment = showPageLink ? HorizontalAlignment.Right : HorizontalAlignment.Center;

        PrimaryButton.Content = u.State switch
        {
            UpdateState.Available or UpdateState.Ready => "下載並更新",
            UpdateState.Failed => "重試",
            _ => "完成",
        };
        PrimaryButton.Visibility = u.State is UpdateState.UpToDate or UpdateState.Available or UpdateState.Ready or UpdateState.Failed ? Visibility.Visible : Visibility.Collapsed;
        SecondaryButton.Content = u.State is UpdateState.Downloading ? "取消下載" : offer ? "稍後" : "關閉";
        SecondaryButton.Visibility = u.State is UpdateState.UpToDate or UpdateState.Installing ? Visibility.Collapsed : Visibility.Visible;
        CloseButton.IsEnabled = u.State != UpdateState.Installing;
    }

    static string FormatTransition(string current, string next)
    {
        string text = $"{current} → {next}";
        return text.Length > 36 ? $"更新至 {next}" : text;
    }

    void Primary(object sender, RoutedEventArgs args)
    {
        switch (updates.State)
        {
            case UpdateState.Available or UpdateState.Ready: install(); break;
            case UpdateState.Failed: if (updates.Latest is not null) install(); else check(); break;
            default: Host.Close(); break;
        }
    }

    void Secondary(object sender, RoutedEventArgs args)
    {
        if (updates.State == UpdateState.Downloading) cancel();
        else Host.Close();
    }

    void SwitchRelease(object sender, RoutedEventArgs args)
    {
        if (updates.Choices.FirstOrDefault(c => c != updates.Latest) is { } other) updates.Choose(other);
    }

    /// <summary>有新版時開它的 Release；已是最新時開目前版本的（開發版的舊 tag 會被刪，改開 Releases 列表）。</summary>
    void OpenPage(object sender, RoutedEventArgs args)
    {
        var u = updates;
        string page = u.Latest is { } latest && u.State is not UpdateState.UpToDate ? latest.PageUrl
            : UpdateService.IsNightly(u.CurrentVersion) ? "https://github.com/tavricccc/featherkey/releases"
            : $"https://github.com/tavricccc/featherkey/releases/tag/v{u.CurrentVersion}";
        MainWindow.Open(page);
    }

    void MinimizeWindow(object sender, RoutedEventArgs args) => Host.Minimize(true);
    void CloseWindow(object sender, RoutedEventArgs args) { if (Host.CanClose()) Host.Close(); }
}
