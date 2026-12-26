using Microsoft.UI.Xaml;
using Shanjie_UI.Setup;

namespace Shanjie_UI;

// 關於：名片顯示版本與一行更新狀態；「檢查更新」與右下角卡片的「查看更新」都開獨立的更新視窗（UpdateWindow）。
// 檢查與下載在這裡執行，關掉更新視窗下載仍在背景繼續，狀態留在名片上。第一次打開「關於」時自動查一次；背景排程與卡片見 UpdateNotice。
public sealed partial class MainWindow
{
    private UpdateService? updates;
    private CancellationTokenSource? updateWork;
    private UpdateWindow? updateWindow;
    private UpdateCard? updateCard;

    private void StartUpdateCheck()
    {
        if (updates is not null) return;
        updates = new UpdateService(UpdateService.RunningVersion(), UpdateService.DataFolder());
        updates.Changed += (_, _) => DispatcherQueue.TryEnqueue(RenderUpdate);
        Closed += (_, _) => { updateWork?.Cancel(); updates.Dispose(); };
        UpdateChannelChoice.SelectedIndex = (int)updates.Channel;
        UpdateChannelChoice.RegisterPropertyChangedCallback(Controls.Segmented.SelectedIndexProperty, (_, _) => ChangeUpdateChannel());
        var notice = new UpdateNotice(UpdateService.DataFolder());
        AutoUpdateToggle.IsOn = notice.Enabled;
        AutoUpdateToggle.RegisterPropertyChangedCallback(Controls.SettingToggle.IsOnProperty, (_, _) => notice.Enabled = AutoUpdateToggle.IsOn);
        RenderUpdate();
        RunUpdate(updates.CheckAsync);
    }

    /// <summary>
    /// 開啟（或帶到前面）更新視窗；手上沒有結果（沒查過、已是最新或查詢失敗）時順便重查一次。
    /// 從右下角卡片開啟而設定視窗沒開時，設定視窗留在背景不顯示，更新視窗關掉時一起結束。
    /// </summary>
    internal void ShowUpdate()
    {
        StartUpdateCheck();
        if (updates is not { } u) return;
        if (updateWindow is { } open) { open.Host.Activate(); return; }
        if (u.State is UpdateState.Idle or UpdateState.UpToDate || u.State is UpdateState.Failed && u.Latest is null) RunUpdate(u.CheckAsync);
        var window = new UpdateWindow(u, () => RunUpdate(u.CheckAsync), StartInstall, () => updateWork?.Cancel());
        window.Closed += (_, _) =>
        {
            updateWindow = null;
            if (!Host.Shown && updateCard is null) Close();
        };
        updateWindow = window;
        window.Host.Show();
    }

    /// <summary>帶出設定視窗；只開了更新視窗時第一次顯示它。</summary>
    internal void Present()
    {
        if (!Host.Shown) Host.Show();
        else Host.Activate();
    }

    private void ChangeUpdateChannel()
    {
        if (updates is not { } u) return;
        // 選項順序與 UpdateChannel 相同：正式版、開發版。
        var channel = (UpdateChannel)Math.Clamp(UpdateChannelChoice.SelectedIndex, 0, (int)UpdateChannel.Nightly);
        if (channel != u.Channel && u.SetChannel(channel)) RunUpdate(u.CheckAsync);
    }

    private void RunUpdate(Func<CancellationToken, Task> work)
    {
        updateWork?.Cancel();
        updateWork = new CancellationTokenSource();
        _ = Guard(work(updateWork.Token));
        // 失敗由服務放進 State／Error。
        static async Task Guard(Task task) { try { await task; } catch (Exception) { } }
    }

    private void RenderUpdate()
    {
        if (updates is not { } u) return;
        var latest = u.Latest;
        string? status = u.State switch
        {
            UpdateState.Checking => "正在檢查更新…",
            UpdateState.UpToDate => "已是最新版本",
            UpdateState.Available or UpdateState.Ready when latest is not null => $"有新版本 {latest.Version}",
            UpdateState.Downloading when latest is not null => $"正在下載 {latest.Version}：{u.DownloadProgress:P0}",
            UpdateState.Installing => "正在開啟安裝程式…",
            UpdateState.Failed => "更新未完成",
            _ => null,
        };
        AboutVersion.Text = status is null ? $"版本 {u.CurrentVersion}" : $"版本 {u.CurrentVersion} · {status}";
        UpdateButton.Style = ButtonStyle(u.State);
        UpdateChannelChoice.IsEnabled = u.State is not (UpdateState.Checking or UpdateState.Downloading or UpdateState.Installing);
    }

    /// <summary>有動作可做（下載、安裝）時用強調色；其餘狀態用主題的一般按鈕。不可設成 null，那會退回系統原生按鈕。</summary>
    internal static Style ButtonStyle(UpdateState state) =>
        (Style)Application.Current.Resources[state is UpdateState.Available or UpdateState.Ready ? "SjAccentButton" : "SjTextButton"];

    private void UpdateAction(object sender, RoutedEventArgs args) => ShowUpdate();

    private void StartInstall()
    {
        if (updates is not { } u || u.Latest is null) return;
        if (u.State is not (UpdateState.Available or UpdateState.Ready or UpdateState.Failed)) return;
        if (updateCard is null)
        {
            var card = UpdateCard.ForService(u, StartInstall, () => updateWork?.Cancel());
            card.Host.Closed += (_, _) =>
            {
                updateCard = null;
                if (!Host.Shown && updateWindow is null) Close();
            };
            updateCard = card;
            card.Host.Show();
        }
        updateWindow?.Host.Close();
        RunUpdate(token => DownloadAndInstall(u, token));
    }

    /// <summary>下載並開啟安裝程式；由右下角卡片接手進度，安裝卡片出現後關閉設定與舊卡片，失敗時留在卡片可重試。</summary>
    private async Task DownloadAndInstall(UpdateService u, CancellationToken token)
    {
        using var started = new EventWaitHandle(false, EventResetMode.ManualReset, UpdateService.UpdateStartedEvent);
        started.Set();
        if (await u.DownloadAndInstallAsync(token)) DispatcherQueue.TryEnqueue(() => { updateCard?.Host.Close(); updateWindow?.Host.Close(); Close(); });
        else started.Reset();
    }

    private void OpenLicenses(object sender, RoutedEventArgs args) =>
        Open(Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "LICENSES")));

    internal static void Open(string target)
    {
        try { System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(target) { UseShellExecute = true })?.Dispose(); }
        catch (Exception) { }
    }
}
