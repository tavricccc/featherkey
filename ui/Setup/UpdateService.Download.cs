using System.Diagnostics;
using System.Security.Cryptography;
using System.Text.RegularExpressions;

namespace Shanjie_UI.Setup;

internal sealed partial class UpdateService
{
    /// <summary>安裝視窗以 --setup --auto-update 開啟後設定這個事件；設定程式等到它才關閉，中間不留空白。</summary>
    internal const string SetupShownEvent = @"Local\Featherkey.UpdateSetupShown";
    /// <summary>使用者在「關於」頁開始下載並安裝時設定，右下角的通知卡片收到就關閉；失敗時清掉。</summary>
    internal const string UpdateStartedEvent = @"Local\Featherkey.UpdateStarted";
    internal static Mutex OpenSession(string signalName, out bool first) => new(false, signalName + ".Session", out first);
    internal static bool UpdateUnderway()
    {
        if (Mutex.TryOpenExisting(UpdateStartedEvent + ".Session", out var session)) { session.Dispose(); return true; }
        if (!EventWaitHandle.TryOpenExisting(UpdateStartedEvent, out var handle)) return false;
        using (handle) return handle.WaitOne(0);
    }

    /// <summary>舊版安裝程式不發 SetupShownEvent；等這麼久安裝程式仍在執行，就當作已經開啟。</summary>
    static readonly TimeSpan SetupShowLimit = TimeSpan.FromMinutes(2);

    /// <summary>有新版時：下載、核對，接著開啟安裝程式。安裝視窗出現後回傳 true，呼叫端接著關閉設定視窗；
    /// 失敗時狀態留在 Failed，可以重試。</summary>
    internal async Task<bool> DownloadAndInstallAsync(CancellationToken cancellationToken)
    {
        if (disposed || Latest is null || State is not (UpdateState.Available or UpdateState.Failed)
            || !await gate.WaitAsync(0).ConfigureAwait(false)) return false;
        using var cancel = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken, lifetime.Token);
        try
        {
            // 具名物件的存在代表已有下載；不持有執行緒鎖，跨 await 也能安全釋放。
            string signalName = source == ProductionSource ? UpdateStartedEvent : $@"Local\Featherkey.Verify.Update.{source.Port}";
            using var session = OpenSession(signalName, out bool first);
            if (!first)
            {
                Set(UpdateState.Failed, "另一個視窗正在更新，請等更新結束後再試");
                return false;
            }
            using var started = new EventWaitHandle(false, EventResetMode.ManualReset, signalName);
            started.Set();
            try
            {
                // ResponseHeadersRead 的 HttpClient 逾時只涵蓋標頭，內容也要能中止。
                cancel.Token.ThrowIfCancellationRequested();
                cancel.CancelAfter(http.Timeout);
                await DownloadCore(cancel.Token).ConfigureAwait(false);
                cancel.Token.ThrowIfCancellationRequested();
                cancel.CancelAfter(Timeout.InfiniteTimeSpan);
                return await InstallAsync(cancel.Token).ConfigureAwait(false);
            }
            finally { started.Reset(); }
        }
        catch (OperationCanceledException)
        {
            if (cancellationToken.IsCancellationRequested || disposed) Set(UpdateState.Available);
            else Set(UpdateState.Failed, "下載逾時，稍後再試");
        }
        catch (Exception e) when (Expected(e)) { Set(UpdateState.Failed, Message(e)); }
        finally { gate.Release(); }
        return false;
    }

    async Task<bool> InstallAsync(CancellationToken cancellationToken)
    {
        if (readyPath is null) throw new InvalidDataException();
        var start = new ProcessStartInfo(readyPath) { UseShellExecute = false, WorkingDirectory = Path.GetDirectoryName(readyPath)! };
        start.ArgumentList.Add("--auto-update");
        Set(UpdateState.Installing);
        bool shown = await HandOff(start, SetupShownEvent, SetupShowLimit, cancellationToken).ConfigureAwait(false);
        if (!shown) Set(UpdateState.Failed, "安裝程式沒能開啟，稍後再試");
        return shown;
    }

    /// <summary>啟動安裝程式並等它的視窗出現（設定 shownEvent）。程序先結束或啟動失敗回傳 false；逾時但仍在執行回傳 true。</summary>
    internal static async Task<bool> HandOff(ProcessStartInfo start, string shownEvent, TimeSpan limit, CancellationToken token)
    {
        try
        {
            using var shown = new EventWaitHandle(false, EventResetMode.ManualReset, shownEvent);
            shown.Reset();
            using var setup = await Task.Run(() => Process.Start(start), token).ConfigureAwait(false);
            if (setup is null) return false;
            var signal = new TaskCompletionSource();
            var wait = ThreadPool.RegisterWaitForSingleObject(shown, (_, _) => signal.TrySetResult(), null, Timeout.Infinite, true);
            try
            {
                using var waiting = CancellationTokenSource.CreateLinkedTokenSource(token);
                var exited = setup.WaitForExitAsync(waiting.Token);
                var expired = Task.Delay(limit, waiting.Token);
                var first = await Task.WhenAny(signal.Task, exited, expired).ConfigureAwait(false);
                waiting.Cancel();
                return shown.WaitOne(0) || first == expired && expired.IsCompletedSuccessfully && !setup.HasExited;
            }
            finally { wait.Unregister(null); }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception or InvalidOperationException or OperationCanceledException) { return false; }
    }

    async Task DownloadCore(CancellationToken token)
    {
        Directory.CreateDirectory(directory);
        string target = Path.Combine(directory, $"Featherkey-Windows-Setup-{Latest!.Version}.exe"), partial = target + ".partial";
        readyPath = null; DownloadProgress = 0; DownloadedBytes = 0; Set(UpdateState.Downloading);
        try
        {
            using var checksum = await GetAsync(Latest.Sums, token).ConfigureAwait(false);
            var match = Regex.Match((await checksum.Content.ReadAsStringAsync(token).ConfigureAwait(false)).Trim(), @"^([a-fA-F0-9]{64})\s+\*?(.+)$");
            if (!match.Success || match.Groups[2].Value.Trim() != Package) throw new InvalidDataException();
            string hash = match.Groups[1].Value;
            if (File.Exists(target) && await Valid(target, hash, token).ConfigureAwait(false)) { Ready(target); return; }
            File.Delete(target);
            using var response = await GetAsync(Latest.Package, token).ConfigureAwait(false);
            using var hasher = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
            long received = 0;
            await using (var input = await response.Content.ReadAsStreamAsync(token).ConfigureAwait(false))
            await using (var output = new FileStream(partial, FileMode.Create, FileAccess.Write, FileShare.None, 262144, true))
            {
                byte[] buffer = new byte[262144]; double notified = 0; var watch = Stopwatch.StartNew();
                int read;
                while ((read = await input.ReadAsync(buffer, token).ConfigureAwait(false)) != 0)
                {
                    hasher.AppendData(buffer, 0, read);
                    await output.WriteAsync(buffer.AsMemory(0, read), token).ConfigureAwait(false); received += read;
                    double progress = Latest.SizeBytes > 0 ? Math.Min(1, (double)received / Latest.SizeBytes) : 0;
                    if (progress - notified >= .01 || watch.ElapsedMilliseconds >= 150)
                    { DownloadedBytes = received; DownloadProgress = progress; notified = progress; watch.Restart(); Changed?.Invoke(this, EventArgs.Empty); }
                }
            }
            if (received != Latest.SizeBytes || !Convert.ToHexString(hasher.GetHashAndReset()).Equals(hash, StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException();
            DownloadedBytes = received;
            File.Move(partial, target, true); Ready(target);
        }
        finally { File.Delete(partial); }
    }

    async Task<bool> Valid(string path, string hash, CancellationToken token)
    {
        if (new FileInfo(path).Length != Latest!.SizeBytes) return false;
        await using var stream = File.OpenRead(path);
        return Convert.ToHexString(await SHA256.HashDataAsync(stream, token).ConfigureAwait(false)).Equals(hash, StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>
    /// 已經裝好的版本（或更舊）的安裝程式，包括更名前的 Shanjie-Windows-Setup-*.exe：更新完成後就用不到。
    /// 比目前新、還沒安裝的下載留著。
    /// </summary>
    void RemoveInstalledDownloads()
    {
        if (!Directory.Exists(directory)) return;
        string[] files;
        try { files = Directory.GetFiles(directory, "*-Windows-Setup-*.exe"); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // 清不掉舊下載不影響設定；真的要下載時會在更新視窗顯示原因。
            StartupDiagnostics.Write(e, "update-cleanup");
            return;
        }
        foreach (string file in files)
        {
            string name = Path.GetFileNameWithoutExtension(file);
            int at = name.IndexOf("-Windows-Setup-", StringComparison.Ordinal);
            if (at < 0) continue;
            string product = name[..at], version = name[(at + "-Windows-Setup-".Length)..];
            if (product is not ("Featherkey" or "Shanjie") || !VersionFormat.IsMatch(version)) continue;
            try { if (product == "Featherkey" && Compare(version, CurrentVersion) > 0) continue; }
            catch (OverflowException) { continue; }
            // 剛完成的更新可能仍在執行那個安裝程式；下次開啟再刪。
            try { File.Delete(file); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        }
    }

    void Ready(string path)
    {
        RemoveInstalledDownloads();
        readyPath = path; DownloadProgress = 1; Set(UpdateState.Ready);
    }
}
