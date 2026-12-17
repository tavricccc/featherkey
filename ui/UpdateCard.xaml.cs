using System.Diagnostics;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Shanjie_UI.Setup;
namespace Shanjie_UI;

/// <summary>螢幕右下角的新版通知，不搶焦點，一分鐘後自動關閉。</summary>
public sealed partial class UpdateCard : UserControl
{
    static readonly TimeSpan Lifetime = TimeSpan.FromMinutes(1);
    readonly UpdateRelease release;
    readonly Microsoft.UI.Dispatching.DispatcherQueueTimer timer;

    /// <param name="startedEvent">只給驗證用的事件名稱，不碰使用者正在顯示的卡片。</param>
    internal UpdateCard(UpdateRelease release, string startedEvent = UpdateService.UpdateStartedEvent)
    {
        this.release = release;
        InitializeComponent();
        VersionText.Text = release.Label + " " + release.Version;
        DetailText.Text = $"{release.SizeBytes / 1024.0 / 1024:0.#} MB · {release.PublishedAt.LocalDateTime:M 月 d 日}發布";
        Root.RequestedTheme = SavedTheme();
        Host = new Glass.GlassWindow(this, "輕羽輸入法有新版本", 340, 148, resizable: false, notification: true);
        timer = DispatcherQueue.CreateTimer();
        timer.Interval = Lifetime; timer.IsRepeating = false;
        timer.Tick += (_, _) => Host.Close();
        Loaded += (_, _) => timer.Start();
        // 使用者已在「關於」頁開始下載並安裝：卡片沒有用了。
        started = new EventWaitHandle(false, EventResetMode.ManualReset, startedEvent);
        startedWait = ThreadPool.RegisterWaitForSingleObject(started, (_, _) => DispatcherQueue.TryEnqueue(() => { timer.Stop(); Host.Close(); }), null, Timeout.Infinite, true);
        Host.Closed += (_, _) => { startedWait.Unregister(null); started.Dispose(); };
    }

    readonly EventWaitHandle started;
    readonly RegisteredWaitHandle startedWait;

    /// <summary>「關於」頁正在下載或安裝更新。</summary>
    internal static bool UpdateUnderway()
    {
        if (!EventWaitHandle.TryOpenExisting(UpdateService.UpdateStartedEvent, out var started)) return false;
        using (started) return started.WaitOne(0);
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

    void Later(object sender, RoutedEventArgs args) { timer.Stop(); Host.Close(); }
    void Open(object sender, RoutedEventArgs args)
    {
        timer.Stop();
        try { Process.Start(new ProcessStartInfo(Environment.ProcessPath!, "--update") { UseShellExecute = false })?.Dispose(); }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or InvalidOperationException) { }
        Host.Close();
    }
}
