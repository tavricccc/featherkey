using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;

namespace Shanjie_UI.Setup;

/// <summary>
/// 背景更新通知的選擇：自動檢查開關（update-auto.txt）、上次排程檢查時間（update-check.txt）與每個版本的通知紀錄（update-notice.txt）。
/// 三者都跟 update-channel.txt 一樣獨立於與核心共用的 profile.ini。正式版排程每 24 小時查一次、同版 24 小時最多通知一次；
/// 開發版每 4 小時查一次、同版 12 小時最多通知一次，出更新的版本不用等；開啟設定程式時只要有新版就通知。
/// </summary>
internal sealed class UpdateNotice(string data)
{
    static readonly TimeSpan StableCheckInterval = TimeSpan.FromHours(24);
    static readonly TimeSpan NightlyCheckInterval = TimeSpan.FromHours(4);
    static readonly TimeSpan StableSnooze = TimeSpan.FromHours(24);
    static readonly TimeSpan NightlySnooze = TimeSpan.FromHours(12);
    static Mutex? single;
    readonly string autoFile = Path.Combine(data, "update-auto.txt");
    readonly string checkFile = Path.Combine(data, "update-check.txt");
    readonly string noticeFile = Path.Combine(data, "update-notice.txt");

    internal bool Enabled
    {
        get
        {
            try { return !File.Exists(autoFile) || File.ReadAllText(autoFile).Trim() != "off"; }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return true; }
        }
        set => Save(autoFile, value ? "on" : "off");
    }

    internal static TimeSpan CheckInterval(UpdateChannel channel) =>
        channel == UpdateChannel.Nightly ? NightlyCheckInterval : StableCheckInterval;

    internal static TimeSpan SnoozeInterval(UpdateChannel channel) =>
        channel == UpdateChannel.Nightly ? NightlySnooze : StableSnooze;

    internal bool ShouldCheck(UpdateChannel channel, DateTimeOffset now)
    {
        string saved;
        try { if (!File.Exists(checkFile)) return true; saved = File.ReadAllText(checkFile).Trim(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return true; }
        return !DateTimeOffset.TryParse(saved, CultureInfo.InvariantCulture, DateTimeStyles.RoundtripKind, out var last)
            || now - last >= CheckInterval(channel);
    }

    internal void Checked(DateTimeOffset now) =>
        Save(checkFile, now.ToString("O", CultureInfo.InvariantCulture));

    internal bool ShouldShow(string version, DateTimeOffset now)
    {
        string[] saved;
        try { if (!File.Exists(noticeFile)) return true; saved = File.ReadAllLines(noticeFile); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return true; }
        if (saved.Length != 2 || saved[0] != version) return true;
        return !DateTimeOffset.TryParse(saved[1], CultureInfo.InvariantCulture, DateTimeStyles.RoundtripKind, out var until) || now >= until;
    }

    internal void Shown(string version, DateTimeOffset now, UpdateChannel channel = UpdateChannel.Stable) =>
        Save(noticeFile, version + "\n" + (now + SnoozeInterval(channel)).ToString("O", CultureInfo.InvariantCulture));

    static void Save(string path, string text)
    {
        try { Directory.CreateDirectory(Path.GetDirectoryName(path)!); File.WriteAllText(path, text); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    /// <summary>--check-update：查到該通知的新版就回傳卡片；關閉、已有一張、尚未到檢查間隔、離線、同版冷卻中、勿擾或全螢幕時回傳 null。
    /// 使用者剛開啟設定程式（fromSettings）時人就在電腦前，不看檢查間隔、通知冷卻或勿擾狀態。</summary>
    internal static async Task<UpdateCard?> Check(bool fromSettings)
    {
        string folder = UpdateService.DataFolder();
        var notice = new UpdateNotice(folder);
        if (!notice.Enabled) return null;
        single = new Mutex(true, @"Local\Shanjie.UpdateNotice.v1", out bool first);
        if (!first) return null;
        using var service = new UpdateService(UpdateService.RunningVersion(), folder);
        var now = DateTimeOffset.UtcNow;
        if (!fromSettings && !notice.ShouldCheck(service.Channel, now)) return null;
        using var timeout = new CancellationTokenSource(TimeSpan.FromMinutes(2));
        await service.CheckAsync(timeout.Token);
        if (!fromSettings && service.State is UpdateState.UpToDate or UpdateState.Available) notice.Checked(now);
        if (!notice.Enabled || service.State != UpdateState.Available || UpdateService.UpdateUnderway()) return null;
        // 開發版通道同時有正式版與開發版時，通知比較新的那個；「關於」頁仍可改選。
        var release = service.Choices[^1];
        if (!fromSettings && (!notice.ShouldShow(release.Version, now) || !AcceptsNotifications())) return null;
        notice.Shown(release.Version, now, service.Channel);
        return new UpdateCard(release);
    }

    /// <summary>開啟設定程式時也查一次，走同一條路：卡片在獨立程序，設定視窗不用等網路。</summary>
    internal static void CheckInBackground()
    {
        if (!new UpdateNotice(UpdateService.DataFolder()).Enabled) return;
        try { Process.Start(new ProcessStartInfo(Environment.ProcessPath!, "--check-update --from-settings") { UseShellExecute = false })?.Dispose(); }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or InvalidOperationException) { }
    }

    /// <summary>QUNS_ACCEPTS_NOTIFICATIONS；全螢幕、簡報與勿擾回傳其他值。查詢失敗時不打擾。</summary>
    static bool AcceptsNotifications() => SHQueryUserNotificationState(out int state) == 0 && state == 5;
    [DllImport("shell32.dll")] static extern int SHQueryUserNotificationState(out int state);
}
