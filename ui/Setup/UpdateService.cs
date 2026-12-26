using System.Diagnostics;
using System.Net;
using System.Net.Http;
using System.Reflection;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Shanjie_UI.Setup;

/// <summary>Idle：還沒查；Checking：查詢中；UpToDate：已是最新；Available：有新版還沒下載；Downloading：下載中；
/// Ready：已下載並核對，接著就開啟安裝程式；Installing：安裝程式啟動中，等它的視窗出現；Failed：這一步失敗（原因在 Error）。</summary>
internal enum UpdateState { Idle, Checking, UpToDate, Available, Downloading, Ready, Installing, Failed }

/// <summary>Stable：只看正式版；Nightly：另外列出比正式版新、main 自動建置的開發版。已不發布測試版，舊的「prerelease」設定讀成 Stable。</summary>
internal enum UpdateChannel { Stable, Nightly }

internal sealed record UpdateRelease(string Version, string Notes, DateTimeOffset PublishedAt, long SizeBytes, string PageUrl, bool Prerelease)
{
    internal Uri Package { get; init; } = null!;
    internal Uri Sums { get; init; } = null!;
    /// <summary>main 自動建置的 X.Y.Z-Nightly.N-&lt;sha6&gt;（或舊格式 X.Y.Z-nightly.N）；也是 GitHub 的 pre-release，但只給開發版通道。</summary>
    internal bool Nightly => UpdateService.IsNightly(Version);
    internal string Label => Nightly ? "開發版" : Prerelease ? "測試版" : "正式版";
}

/// <summary>
/// 從正式 repo 的 GitHub Releases 取比目前新的最新正式版與最新測試版或開發版（pre-release，只在比正式版新時列出），使用者選一個；下載單檔安裝程式並核對 Release 附的 SHA-256，
/// 再以 <c>--auto-update</c> 啟動：安裝視窗自己裝完並開啟新版設定。做法參考 Pane 的 UpdateService。
/// </summary>
internal sealed class UpdateService : IDisposable
{
    internal static readonly Uri ProductionSource = new("https://api.github.com/repos/tavricccc/featherkey/releases?per_page=30");
    internal const string Package = "Featherkey-Windows-Setup.exe";
    readonly HttpClient http;
    readonly Uri source;
    readonly string directory;
    readonly string channelFile;
    readonly SemaphoreSlim gate = new(1);
    readonly CancellationTokenSource lifetime = new();
    DateTimeOffset retryAfter;
    string? readyPath;
    bool disposed;
    internal string CurrentVersion { get; }
    internal UpdateState State { get; private set; }
    /// <summary>要檢查的通道；存在 update-channel.txt，與核心共用的 profile.ini 無關。</summary>
    internal UpdateChannel Channel { get; private set; }
    /// <summary>使用者選定要下載的版本；預設是最新的（開發版通道有開發版時就是開發版）。</summary>
    internal UpdateRelease? Latest { get; private set; }
    /// <summary>可選的新版：正式版在前，開發版在後；最多各一個。</summary>
    internal IReadOnlyList<UpdateRelease> Choices { get; private set; } = [];
    internal double DownloadProgress { get; private set; }
    internal long DownloadedBytes { get; private set; }
    internal string? Error { get; private set; }
    /// <summary>任何狀態變化；可能在背景執行緒觸發，介面自己切回 UI 執行緒。</summary>
    internal event EventHandler? Changed;

    /// <param name="testSource">只給測試用的本機 HTTP 來源；產品不讀任何更新來源的環境變數。</param>
    internal UpdateService(string version, string data, Uri? testSource = null)
    {
        CurrentVersion = version; directory = Path.Combine(data, "updates"); source = testSource ?? ProductionSource;
        channelFile = Path.Combine(data, "update-channel.txt");
        if (testSource != null && (testSource.Scheme != "http" || testSource.Host != "127.0.0.1"))
            throw new ArgumentException("測試來源必須是本機 HTTP 服務");
        Channel = LoadChannel();
        RemoveInstalledDownloads();
        http = new(new HttpClientHandler { UseCookies = false, UseDefaultCredentials = false, AllowAutoRedirect = false });
        http.DefaultRequestHeaders.UserAgent.ParseAdd("Shanjie-Windows/" + version);
        http.Timeout = TimeSpan.FromMinutes(10);
    }

    /// <summary>執行中的版本；測試版與開發版保留 -beta.N／-Nightly.N-&lt;sha6&gt; 後綴（去掉 + 之後的組建資訊），否則更新檢查會把它們當成正式版。</summary>
    internal static string RunningVersion()
    {
        var assembly = typeof(UpdateService).Assembly;
        string? informational = assembly.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion?.Split('+')[0];
        if (informational != null && VersionFormat.IsMatch(informational)) return informational;
        var v = assembly.GetName().Version ?? new Version(0, 0, 0);
        return $"{v.Major}.{v.Minor}.{Math.Max(0, v.Build)}";
    }

    /// <summary>讀 update-channel.txt；沒有檔案時跟隨執行中的版本：開發版預設開發版通道，其餘（含舊的測試版）為正式版。
    /// 開發版會把通道寫進檔案，之後更新到正式版仍留在開發版通道。舊版存的「prerelease」改寫成正式版。</summary>
    UpdateChannel LoadChannel()
    {
        try
        {
            if (File.Exists(channelFile))
            {
                string saved = File.ReadAllText(channelFile).Trim();
                if (saved == "nightly") return UpdateChannel.Nightly;
                if (saved == "prerelease") SaveChannel(UpdateChannel.Stable);
                return UpdateChannel.Stable;
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        if (IsNightly(CurrentVersion)) { SaveChannel(UpdateChannel.Nightly); return UpdateChannel.Nightly; }
        return UpdateChannel.Stable;
    }

    void SaveChannel(UpdateChannel channel)
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(channelFile)!);
            File.WriteAllText(channelFile, channel == UpdateChannel.Nightly ? "nightly" : "stable");
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    /// <summary>切換通道並寫入檔案；寫入失敗時這次執行仍使用新通道。檢查或下載中不切換。舊通道的選擇一併清掉，重新檢查失敗時才不會下載到它。</summary>
    internal bool SetChannel(UpdateChannel channel)
    {
        if (State is UpdateState.Checking or UpdateState.Downloading or UpdateState.Installing) return false;
        Channel = channel;
        SaveChannel(channel);
        Latest = null; readyPath = null; Choices = [];
        Set(UpdateState.Idle);
        return true;
    }

    /// <summary>X.Y.Z，開發版的 X.Y.Z-Nightly.N-&lt;sha6&gt;（或舊格式 X.Y.Z-nightly.N），或已安裝的舊測試版 X.Y.Z-beta.N。</summary>
    static readonly Regex VersionFormat = new(@"^\d+\.\d+\.\d+(-beta\.\d+|-[Nn]ightly\.\d+(-[0-9a-f]{6})?)?$", RegexOptions.CultureInvariant);
    internal static bool IsNightly(string version) => version.Contains("-nightly.", StringComparison.OrdinalIgnoreCase);

    /// <summary>The user data folder as the native side resolves it, which also moves one from before the rename.</summary>
    internal static string DataFolder() => Path.GetDirectoryName(Models.ProfileStore.Path)!;

    /// <summary>
    /// 依 semver 比較；a 比 b 新回傳正數。先逐段比 X.Y.Z；數字相同時，沒有後綴的正式版比有後綴的測試版新，
    /// 兩個測試版再逐段比後綴（beta.2 比 beta.1 新，beta.10 比 beta.2 新；nightly 依字母排在 beta 之後）。
    /// </summary>
    internal static int Compare(string a, string b)
    {
        string[] x = a.Split('-', 2), y = b.Split('-', 2);
        int[] cx = x[0].Split('.').Select(int.Parse).ToArray(), cy = y[0].Split('.').Select(int.Parse).ToArray();
        for (int i = 0; i < Math.Max(cx.Length, cy.Length); i++)
        {
            int d = (i < cx.Length ? cx[i] : 0).CompareTo(i < cy.Length ? cy[i] : 0);
            if (d != 0) return d;
        }
        if (x.Length != y.Length) return x.Length == 1 ? 1 : -1;
        if (x.Length == 1) return 0;
        string[] px = x[1].Split(['.', '-']), py = y[1].Split(['.', '-']);
        for (int i = 0; i < Math.Min(px.Length, py.Length); i++)
        {
            bool nx = int.TryParse(px[i], out int vx), ny = int.TryParse(py[i], out int vy);
            int d = nx && ny ? vx.CompareTo(vy) : nx ? -1 : ny ? 1 : string.Compare(px[i], py[i], StringComparison.OrdinalIgnoreCase);
            if (d != 0) return d;
        }
        return px.Length.CompareTo(py.Length);
    }

    void Set(UpdateState state, string? error = null) { State = state; Error = error; Changed?.Invoke(this, EventArgs.Empty); }

    internal async Task CheckAsync(CancellationToken cancellationToken)
    {
        if (disposed || !await gate.WaitAsync(0, cancellationToken).ConfigureAwait(false)) return;
        using var cancel = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken, lifetime.Token);
        try
        {
            if (DateTimeOffset.UtcNow < retryAfter) { Set(UpdateState.Failed, "GitHub 暫時限制了檢查次數，過一會兒再試"); return; }
            Set(UpdateState.Checking);
            using var response = await GetAsync(source, cancel.Token).ConfigureAwait(false);
            using var json = JsonDocument.Parse(await response.Content.ReadAsStringAsync(cancel.Token).ConfigureAwait(false));
            Latest = null; readyPath = null; Choices = [];
            var found = json.RootElement.EnumerateArray().Select(Parse).OfType<UpdateRelease>()
                .Where(r => Compare(r.Version, CurrentVersion) > 0).ToList();
            var stable = found.Where(r => !r.Prerelease).MaxBy(r => r.Version, Comparer<string>.Create(Compare));
            // 開發版通道另外列出比正式版新的開發版；X.Y.Z-Nightly.N-<sha6> 排在同一個 X.Y.Z 的正式版之前。
            var preview = Channel == UpdateChannel.Stable ? null
                : found.Where(r => r.Nightly && (stable is null || Compare(r.Version, stable.Version) > 0))
                    .MaxBy(r => r.Version, Comparer<string>.Create(Compare));
            Choices = new[] { stable, preview }.OfType<UpdateRelease>().ToArray();
            if (Choices.Count == 0) { Set(UpdateState.UpToDate); return; }
            // 預設最新的那個：開發版通道直接更新到開發版，不先停在正式版；正式版仍可改選。
            Latest = Choices[^1];
            Set(UpdateState.Available);
        }
        catch (OperationCanceledException) { Set(cancel.IsCancellationRequested ? UpdateState.Idle : UpdateState.Failed, cancel.IsCancellationRequested ? null : "連 GitHub 逾時，稍後再試"); }
        catch (Exception e) when (Expected(e)) { Set(UpdateState.Failed, Message(e)); }
        finally { gate.Release(); }
    }

    /// <summary>改選另一個版本（還沒開始下載或下載失敗時）。</summary>
    internal void Choose(UpdateRelease release)
    {
        if (!Choices.Contains(release) || State is UpdateState.Checking or UpdateState.Downloading or UpdateState.Installing) return;
        Latest = release; readyPath = null; Set(UpdateState.Available);
    }

    /// <summary>直接指定已查到的新版（右下角通知卡原地開始下載用，不必重查 GitHub）。</summary>
    internal void UseRelease(UpdateRelease release)
    {
        if (State is UpdateState.Checking or UpdateState.Downloading or UpdateState.Installing) return;
        Choices = [release]; Latest = release; readyPath = null; Set(UpdateState.Available);
    }

    /// <summary>一筆 Release；草稿、版本號不合格式或缺安裝檔與 .sha256 的略過。</summary>
    UpdateRelease? Parse(JsonElement root)
    {
        if (root.GetProperty("draft").GetBoolean()) return null;
        string version = root.GetProperty("tag_name").GetString()!.TrimStart('v');
        if (!VersionFormat.IsMatch(version)) return null;
        var files = root.GetProperty("assets").EnumerateArray().ToArray();
        var package = files.FirstOrDefault(f => f.GetProperty("name").GetString() == Package);
        var sums = files.FirstOrDefault(f => f.GetProperty("name").GetString() == Package + ".sha256");
        if (package.ValueKind == JsonValueKind.Undefined || sums.ValueKind == JsonValueKind.Undefined) return null;
        return new(version, CleanNotes(root.GetProperty("body").GetString() ?? ""), root.GetProperty("published_at").GetDateTimeOffset(),
            package.GetProperty("size").GetInt64(), ValidateUrl(root.GetProperty("html_url").GetString()!).AbsoluteUri, root.GetProperty("prerelease").GetBoolean())
        {
            Package = ValidateUrl(package.GetProperty("browser_download_url").GetString()!),
            Sums = ValidateUrl(sums.GetProperty("browser_download_url").GetString()!),
        };
    }

    internal async Task DownloadAsync(CancellationToken cancellationToken)
    {
        if (disposed || !await gate.WaitAsync(0, cancellationToken).ConfigureAwait(false)) return;
        using var cancel = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken, lifetime.Token);
        try { if (Latest != null) await DownloadCore(cancel.Token).ConfigureAwait(false); }
        catch (OperationCanceledException) { Set(cancel.IsCancellationRequested ? UpdateState.Available : UpdateState.Failed, cancel.IsCancellationRequested ? null : "下載逾時，稍後再試"); }
        catch (Exception e) when (Expected(e)) { Set(UpdateState.Failed, Message(e)); }
        finally { gate.Release(); }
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
            string product = name[..at], version = name[(at + "-Windows-Setup-".Length)..];
            if (product is not ("Featherkey" or "Shanjie") || !VersionFormat.IsMatch(version)) continue;
            if (product == "Featherkey" && Compare(version, CurrentVersion) > 0) continue;
            // 剛完成的更新可能仍在執行那個安裝程式；下次開啟再刪。
            try { File.Delete(file); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        }
    }

    void Ready(string path)
    {
        // 只留這次下載的安裝程式。
        foreach (string old in Directory.EnumerateFiles(directory, "Featherkey-Windows-Setup-*.exe")) if (old != path) File.Delete(old);
        RemoveInstalledDownloads();
        readyPath = path; DownloadProgress = 1; Set(UpdateState.Ready);
    }

    Uri ValidateUrl(string text)
    {
        var url = new Uri(text);
        bool allowed = source != ProductionSource ? url.Scheme == "http" && url.Host == "127.0.0.1" && url.Port == source.Port :
            url.Scheme == "https" && (url.Host == "github.com" || url.Host == "api.github.com" || url.Host.EndsWith(".githubusercontent.com", StringComparison.OrdinalIgnoreCase));
        if (!allowed || url.UserInfo.Length != 0) throw new InvalidDataException();
        return url;
    }

    async Task<HttpResponseMessage> GetAsync(Uri url, CancellationToken token)
    {
        for (int redirects = 0; redirects < 6; redirects++)
        {
            var response = await http.GetAsync(url, HttpCompletionOption.ResponseHeadersRead, token).ConfigureAwait(false);
            if ((int)response.StatusCode is 403 or 429)
            {
                retryAfter = DateTimeOffset.UtcNow.AddHours(1);
                if (response.Headers.RetryAfter?.Delta is { } delay && DateTimeOffset.UtcNow + delay > retryAfter) retryAfter = DateTimeOffset.UtcNow + delay;
                if (response.Headers.TryGetValues("X-RateLimit-Reset", out var values) && long.TryParse(values.FirstOrDefault(), out long seconds))
                { var reset = DateTimeOffset.FromUnixTimeSeconds(seconds); if (reset > retryAfter) retryAfter = reset; }
                response.Dispose(); throw new HttpRequestException("限流", null, HttpStatusCode.TooManyRequests);
            }
            if ((int)response.StatusCode is 301 or 302 or 303 or 307 or 308)
            {
                var location = response.Headers.Location; response.Dispose();
                url = ValidateUrl(new Uri(url, location ?? throw new InvalidDataException()).AbsoluteUri); continue;
            }
            if (!response.IsSuccessStatusCode) { var status = response.StatusCode; response.Dispose(); throw new HttpRequestException("請求失敗", null, status); }
            return response;
        }
        throw new HttpRequestException("重新導向過多");
    }

    /// <summary>The Markdown <see cref="Controls.ReleaseNotesView"/> shows: links become their text, HTML (the release marker) goes.</summary>
    internal static string CleanNotes(string notes)
    {
        notes = Regex.Replace(notes, @"<!--.*?-->", "", RegexOptions.Singleline);
        notes = Regex.Replace(notes, @"!?\[([^\]]*)\]\([^)]*\)", "$1");
        notes = Regex.Replace(notes, @"<[^>]+>", "");
        // PR 編號在 GitHub 上是連結，在 App 裡點不了，只留文字。
        notes = Regex.Replace(notes, @"\s*[（(]#\d+(?:[、,，]\s*#\d+)*[）)]", "").Trim();
        return notes[..Math.Min(8000, notes.Length)];
    }

    static bool Expected(Exception e) => e is InvalidDataException or HttpRequestException or IOException or UnauthorizedAccessException or JsonException or InvalidOperationException or FormatException or ArgumentException;

    static string Message(Exception e) => e switch
    {
        InvalidDataException => "下載的檔案不完整，已刪除，稍後再試",
        HttpRequestException { StatusCode: HttpStatusCode.TooManyRequests } => "GitHub 暫時限制了檢查次數，過一會兒再試",
        HttpRequestException { StatusCode: HttpStatusCode.NotFound } => "找不到 Release",
        HttpRequestException => "連不上 GitHub，檢查網路後再試",
        UnauthorizedAccessException or IOException => "更新檔存不下來，看看磁碟空間夠不夠",
        _ => "看不懂 GitHub 回傳的更新資訊，稍後再試",
    };

    /// <summary>安裝視窗以 --setup --auto-update 開啟後設定這個事件；設定程式等到它才關閉，中間不留空白。</summary>
    internal const string SetupShownEvent = @"Local\Featherkey.UpdateSetupShown";
    /// <summary>使用者在「關於」頁開始下載並安裝時設定，右下角的通知卡片收到就關閉；失敗時清掉。</summary>
    internal const string UpdateStartedEvent = @"Local\Featherkey.UpdateStarted";
    /// <summary>舊版安裝程式不發 SetupShownEvent；等這麼久安裝程式仍在執行，就當作已經開啟。</summary>
    static readonly TimeSpan SetupShowLimit = TimeSpan.FromMinutes(2);

    /// <summary>有新版時：下載、核對，接著開啟安裝程式。安裝視窗出現後回傳 true，呼叫端接著關閉設定視窗；
    /// 失敗時狀態留在 Failed，可以重試。</summary>
    internal async Task<bool> DownloadAndInstallAsync(CancellationToken cancellationToken)
    {
        if (State is UpdateState.Available or UpdateState.Failed && Latest != null) await DownloadAsync(cancellationToken).ConfigureAwait(false);
        return State == UpdateState.Ready && await InstallAsync(cancellationToken).ConfigureAwait(false);
    }

    /// <summary>只在 Ready 時：在背景以自動更新方式啟動安裝程式，等它的視窗出現；建立程序時防毒會掃描整個安裝檔，不能放在介面執行緒。</summary>
    internal async Task<bool> InstallAsync(CancellationToken cancellationToken)
    {
        if (disposed || State != UpdateState.Ready || readyPath == null) return false;
        var start = new ProcessStartInfo(readyPath) { UseShellExecute = false, WorkingDirectory = Path.GetDirectoryName(readyPath)! };
        start.ArgumentList.Add("--auto-update");
        Set(UpdateState.Installing);
        bool shown = await HandOff(start, SetupShownEvent, SetupShowLimit, cancellationToken).ConfigureAwait(false);
        if (!shown && !cancellationToken.IsCancellationRequested) Set(UpdateState.Failed, "安裝程式沒能開啟，稍後再試");
        return shown;
    }

    /// <summary>啟動安裝程式並等它的視窗出現（設定 shownEvent）。程序先結束或啟動失敗回傳 false；逾時但仍在執行回傳 true。</summary>
    internal static async Task<bool> HandOff(ProcessStartInfo start, string shownEvent, TimeSpan limit, CancellationToken token)
    {
        using var shown = new EventWaitHandle(false, EventResetMode.ManualReset, shownEvent);
        shown.Reset();
        try
        {
            using var setup = await Task.Run(() => Process.Start(start), token).ConfigureAwait(false);
            if (setup is null) return false;
            var signal = new TaskCompletionSource();
            var wait = ThreadPool.RegisterWaitForSingleObject(shown, (_, _) => signal.TrySetResult(), null, Timeout.Infinite, true);
            try
            {
                var exited = setup.WaitForExitAsync(token);
                var expired = Task.Delay(limit, token);
                var first = await Task.WhenAny(signal.Task, exited, expired).ConfigureAwait(false);
                return shown.WaitOne(0) || first == expired && expired.IsCompletedSuccessfully && !setup.HasExited;
            }
            finally { wait.Unregister(null); }
        }
        catch (Exception e) when (e is IOException or System.ComponentModel.Win32Exception or InvalidOperationException or OperationCanceledException) { return false; }
    }

    public void Dispose() { if (disposed) return; disposed = true; lifetime.Cancel(); http.Dispose(); }
}
