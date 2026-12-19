using Microsoft.UI.Xaml;
using Shanjie_UI.Setup;
namespace Shanjie_UI;

/// <summary>
/// 檢查更新的獨立視窗，版面與安裝視窗相同：查詢結果、完整更新說明、下載進度與重試都在這裡。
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
        Host = new Glass.GlassWindow(this, "輕羽注音更新", 480, 580, resizable: false);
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
            UpdateState.Downloading when latest is not null => $"正在下載 {latest.Version}",
            UpdateState.Installing => "正在啟動更新程式",
            UpdateState.Failed => "更新未完成",
            _ when latest is not null => $"發現新版本（{latest.Label}）",
            _ => "檢查更新",
        };
        bool showVersion = latest is not null && u.State is UpdateState.Available or UpdateState.Ready or UpdateState.Downloading or UpdateState.Installing;
        VersionText.Visibility = showVersion ? Visibility.Visible : Visibility.Collapsed;
        if (showVersion) VersionText.Text = $"{u.CurrentVersion} → {latest!.Version}";
        StatusText.Text = u.State switch
        {
            UpdateState.Idle or UpdateState.Checking => "正在向 GitHub 查詢…",
            UpdateState.UpToDate => $"目前的 {u.CurrentVersion} 就是最新版本。",
            UpdateState.Available or UpdateState.Ready when latest is not null =>
                $"安裝檔 {Size(latest.SizeBytes)} · {latest.PublishedAt.LocalDateTime:M 月 d 日}發布\n個人詞庫、選字學習與設定都會保留。",
            UpdateState.Downloading when latest is not null =>
                $"{Size(u.DownloadedBytes)} / {Size(latest.SizeBytes)}（{u.DownloadProgress:P0}）",
            UpdateState.Downloading => $"{u.DownloadProgress:P0}",
            UpdateState.Installing => "更新完成後會自動開啟新版。",
            UpdateState.Failed => u.Error ?? "稍後再試。",
            _ => "",
        };
        Progress.Visibility = u.State is UpdateState.Idle or UpdateState.Checking or UpdateState.Downloading or UpdateState.Installing ? Visibility.Visible : Visibility.Collapsed;
        Progress.IsIndeterminate = u.State is not UpdateState.Downloading;
        Progress.Value = u.DownloadProgress;
        var other = u.Choices.FirstOrDefault(c => c != latest);
        SwitchLink.Visibility = other is not null && offer ? Visibility.Visible : Visibility.Collapsed;
        SwitchLink.Content = other is null ? "" : $"改選{ReleaseName(other)}";
        PageLink.Visibility = u.State is UpdateState.Idle or UpdateState.Checking or UpdateState.Installing ? Visibility.Collapsed : Visibility.Visible;
        string shown = notes ? latest!.Notes : "";
        if (shown != shownNotes) { shownNotes = shown; Notes.Show(shown); }
        NotesCard.Visibility = Notes.IsEmpty ? Visibility.Collapsed : Visibility.Visible;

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
