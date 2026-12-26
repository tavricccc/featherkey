using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Shanjie_UI.Setup;
using System.Security.AccessControl;
using System.Security.Principal;
using Windows.Graphics;
namespace Shanjie_UI.Verification;

/// <summary>Offscreen check of the setup pages. Never starts featherkey-manager or touches the install.</summary>
internal static class SetupVerifier
{
    private static void Check(bool condition, string message) { if (!condition) throw new InvalidDataException(message); }

    /// <summary>Update channel filtering against a canned release list served on 127.0.0.1; nothing leaves the machine.</summary>
    private static async Task CheckUpdateChannels()
    {
        int port;
        using (var probe = new System.Net.Sockets.TcpListener(System.Net.IPAddress.Loopback, 0)) { probe.Start(); port = ((System.Net.IPEndPoint)probe.LocalEndpoint).Port; }
        using var listener = new System.Net.HttpListener();
        listener.Prefixes.Add($"http://127.0.0.1:{port}/");
        listener.Start();
        string body = "[]";
        var server = Task.Run(async () =>
        {
            while (listener.IsListening)
            {
                try
                {
                    var context = await listener.GetContextAsync();
                    byte[] bytes = System.Text.Encoding.UTF8.GetBytes(body);
                    context.Response.ContentType = "application/json";
                    await context.Response.OutputStream.WriteAsync(bytes);
                    context.Response.Close();
                }
                catch (Exception) { break; }
            }
        });
        string Release(string tag, bool pre) => $$"""
            {"draft":false,"tag_name":"v{{tag}}","prerelease":{{(pre ? "true" : "false")}},"body":"","published_at":"2026-01-01T00:00:00Z","html_url":"http://127.0.0.1:{{port}}/r/{{tag}}",
             "assets":[{"name":"Featherkey-Windows-Setup.exe","size":1,"browser_download_url":"http://127.0.0.1:{{port}}/a/{{tag}}/exe"},
                       {"name":"Featherkey-Windows-Setup.exe.sha256","size":1,"browser_download_url":"http://127.0.0.1:{{port}}/a/{{tag}}/sha"}]}
            """;
        string[] data = [Path.Combine(Path.GetTempPath(), "shanjie-channel-" + Guid.NewGuid().ToString("N")), Path.Combine(Path.GetTempPath(), "shanjie-channel-" + Guid.NewGuid().ToString("N"))];
        var uri = new Uri($"http://127.0.0.1:{port}/");
        try
        {
            // Stable channel (default for a stable build) hides newer nightly and old beta builds; the nightly channel shows only the nightly, and is remembered.
            body = $"[{Release("0.15.3", false)},{Release("0.15.4-beta.1", true)},{Release("0.15.4-Nightly.7-a1b2c3", true)}]";
            // Installers for the running or an older version, under either name, go; a newer download and other files stay.
            string updates = Path.Combine(data[0], "updates");
            Directory.CreateDirectory(updates);
            string[] installed = ["Featherkey-Windows-Setup-0.15.3.exe", "Featherkey-Windows-Setup-0.15.3-beta.2.exe", "Shanjie-Windows-Setup-0.16.0.exe"];
            string[] untouched = ["Featherkey-Windows-Setup-0.15.4-beta.1.exe", "Other-Windows-Setup-0.1.0.exe", "notes.txt"];
            foreach (string name in installed.Concat(untouched)) File.WriteAllText(Path.Combine(updates, name), "");
            using (var service = new UpdateService("0.15.3", data[0], uri))
            {
                Check(installed.All(name => !File.Exists(Path.Combine(updates, name))), "Installers for the installed version were kept");
                Check(untouched.All(name => File.Exists(Path.Combine(updates, name))), "A newer download or an unrelated file was removed");
                await service.CheckAsync(CancellationToken.None);
                Check(service.Channel == UpdateChannel.Stable && service.State == UpdateState.UpToDate && service.Choices.Count == 0, "Stable channel offered a beta or nightly build");
                Check(service.SetChannel(UpdateChannel.Nightly), "Channel could not be switched to nightly");
                await service.CheckAsync(CancellationToken.None);
                Check(service.Choices.Count == 1 && service.Latest is { Nightly: true, Version: "0.15.4-Nightly.7-a1b2c3", Label: "開發版" }, "The nightly channel did not offer only the nightly build");
                string valid = body;
                body = "[{}]";
                await service.CheckAsync(CancellationToken.None);
                Check(service.State == UpdateState.Failed && service.Latest is null && service.Choices.Count == 0,
                    "A failed check offered a stale installer");
                body = valid;
                await service.CheckAsync(CancellationToken.None);
                Check(service.State == UpdateState.Available, "A failed check could not be retried");
                await CheckDownloadLifetime(uri, data[0], service.Latest!);
                // Leaving the channel drops its release, so a failed re-check cannot download it.
                Check(service.SetChannel(UpdateChannel.Stable), "Channel could not be switched back");
                Check(service.Latest is null && service.Choices.Count == 0 && service.State == UpdateState.Idle, "Switching channel kept the old channel's release");
                Check(service.SetChannel(UpdateChannel.Nightly), "Channel could not be switched again");
            }
            // A download folder this user may not list (left by an elevated run) must not stop the settings from opening.
            var locked = new DirectoryInfo(updates);
            var denied = new FileSystemAccessRule(WindowsIdentity.GetCurrent().User!, FileSystemRights.ListDirectory, AccessControlType.Deny);
            var security = locked.GetAccessControl();
            security.AddAccessRule(denied); locked.SetAccessControl(security);
            try { new UpdateService("0.15.3", data[0], uri).Dispose(); }
            finally { security.RemoveAccessRule(denied); locked.SetAccessControl(security); }
            using (var again = new UpdateService("0.15.3", data[0], uri)) Check(again.Channel == UpdateChannel.Nightly, "The nightly channel was not remembered");

            // The beta channel is gone: a saved "prerelease" choice becomes stable and is rewritten.
            string choice = Path.Combine(data[1], "update-channel.txt");
            Directory.CreateDirectory(data[1]);
            File.WriteAllText(choice, "prerelease");
            using (var migrated = new UpdateService("0.15.3", data[1], uri))
            {
                Check(migrated.Channel == UpdateChannel.Stable, "A saved beta channel choice did not become stable");
                await migrated.CheckAsync(CancellationToken.None);
                Check(migrated.State == UpdateState.UpToDate, "A migrated beta channel still offered a beta or nightly build");
            }
            Check(File.ReadAllText(choice).Trim() == "stable", "A saved beta channel choice was not rewritten");
            File.Delete(choice);
            // An installed beta build without a choice follows the stable channel and gets its own stable release, not a later beta.
            body = $"[{Release("0.15.4-beta.2", true)},{Release("0.15.4-beta.3", true)},{Release("0.15.4", false)}]";
            using (var beta = new UpdateService("0.15.4-beta.2", data[1], uri))
            {
                Check(beta.Channel == UpdateChannel.Stable, "A beta build did not default to the stable channel");
                await beta.CheckAsync(CancellationToken.None);
                Check(beta.Choices.Count == 1 && beta.Latest is { Version: "0.15.4", Prerelease: false }, "A beta build was not offered its stable release alone");
            }
            // A manual choice is kept across upgrades.
            File.WriteAllText(Path.Combine(data[0], "update-channel.txt"), "stable");
            using (var kept = new UpdateService("0.15.4-Nightly.8-123456", data[0], uri)) Check(kept.Channel == UpdateChannel.Stable, "A nightly build overrode the manual stable choice");
            // data[1] has no manual channel choice, so the channel follows the running build.
            Check(!File.Exists(Path.Combine(data[1], "update-channel.txt")), "The second profile already has a channel choice");
            body = $"[{Release("0.15.4-Nightly.7-a1b2c3", true)},{Release("0.15.4-Nightly.10-d4e5f6", true)}]";
            using (var nightly = new UpdateService("0.15.4-Nightly.7-a1b2c3", data[1], uri))
            {
                Check(nightly.Channel == UpdateChannel.Nightly, "A nightly build did not default to the nightly channel");
                await nightly.CheckAsync(CancellationToken.None);
                Check(nightly.Latest?.Version == "0.15.4-Nightly.10-d4e5f6", "A nightly build was not offered the next nightly");
                body = $"[{Release("0.15.4-Nightly.10-d4e5f6", true)},{Release("0.15.4", false)}]";
                await nightly.CheckAsync(CancellationToken.None);
                Check(nightly.Choices.Count == 1 && nightly.Latest is { Version: "0.15.4", Prerelease: false }, "The stable release did not replace the older nightly");
                // With both a newer stable release and an even newer nightly, go straight to the nightly; the stable one stays selectable.
                body = $"[{Release("0.15.4", false)},{Release("0.15.5-Nightly.1-012345", true)}]";
                await nightly.CheckAsync(CancellationToken.None);
                Check(nightly.Choices.Count == 2 && nightly.Latest?.Version == "0.15.5-Nightly.1-012345", "The nightly channel stopped at the stable release before the newer nightly");
            }
            using (var stable = new UpdateService("0.15.4", data[1], uri))
                Check(stable.Channel == UpdateChannel.Nightly, "Updating a nightly build to the stable release left the nightly channel");
        }
        finally
        {
            listener.Stop();
            await server;
            foreach (var folder in data) try { Directory.Delete(folder, true); } catch (IOException) { }
        }
    }

    private static async Task CheckDownloadLifetime(Uri source, string data, UpdateRelease release)
    {
        using var service = new UpdateService("0.15.3", data, source);
        service.UseRelease(release);
        var settings = new MainWindow();
        settings.AttachUpdates(service);
        var card = settings.CreateDownloadCard(service);
        var closed = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        card.Host.Closed += (_, _) => closed.TrySetResult();
        settings.Close();

        // 下載開始時關閉卡片應取消下載，等工作結束才關閉，不能先釋放服務。
        using var other = new UpdateService("0.15.3", data, source);
        other.UseRelease(release);
        Task<bool>? competing = null;
        bool downloading = false;
        void Cancel(object? sender, EventArgs args)
        {
            if (service.State != UpdateState.Downloading) return;
            downloading = true;
            competing = other.DownloadAndInstallAsync(CancellationToken.None);
            Check(!card.Host.CanClose(), "Download closed before cancellation completed");
        }
        service.Changed += Cancel;
        card.StartDownload();
        service.Changed -= Cancel;
        Check(downloading, "Closing settings disabled the download card");
        Check(competing is not null && !await competing && other.Error?.Contains("另一個視窗") == true,
            "Two windows started the same update");
        await closed.Task.WaitAsync(TimeSpan.FromSeconds(5));
        Check(service.State == UpdateState.Available, "Cancelling left the update in progress");

        // 本機伺服器傳回的是版本清單，第二次應能開始下載並拒絕無效的校驗檔。
        bool restarted = false;
        other.Changed += (_, _) => restarted |= other.State == UpdateState.Downloading;
        Check(!await other.DownloadAndInstallAsync(CancellationToken.None) && restarted && other.State == UpdateState.Failed,
            "Cancelled update blocked a new attempt or accepted an invalid checksum");
    }

    /// <summary>Scheduled checks show the same version at most once a day; a newer version does not wait.</summary>
    private static void CheckUpdateNotice()
    {
        string folder = Path.Combine(Path.GetTempPath(), "shanjie-notice-" + Guid.NewGuid().ToString("N"));
        var now = new DateTimeOffset(2026, 1, 1, 0, 0, 0, TimeSpan.Zero);
        try
        {
            var notice = new UpdateNotice(folder);
            Check(notice.Enabled, "Automatic checks must default to on");
            Check(notice.ShouldShow("1.0.0", now), "A first notice was withheld");
            notice.Shown("1.0.0", now);
            Check(!notice.ShouldShow("1.0.0", now.AddHours(23)), "Shown twice within the day");
            Check(new UpdateNotice(folder).ShouldShow("1.0.0", now.AddHours(24)), "Not shown again the next day");
            Check(notice.ShouldShow("1.0.1", now.AddHours(1)), "A newer version waited for the older notice");
            File.WriteAllText(Path.Combine(folder, "update-notice.txt"), "garbage");
            Check(notice.ShouldShow("1.0.0", now), "An unreadable record withheld the notice");
            Check(notice.ShouldCheck(UpdateChannel.Stable, now), "First stable check was withheld");
            notice.Checked(now);
            Check(!notice.ShouldCheck(UpdateChannel.Stable, now.AddHours(23)), "Stable channel checked before 24 hours");
            Check(notice.ShouldCheck(UpdateChannel.Stable, now.AddHours(24)), "Stable channel did not check after 24 hours");
            Check(!notice.ShouldCheck(UpdateChannel.Nightly, now.AddHours(3)), "Nightly channel checked before 4 hours");
            Check(notice.ShouldCheck(UpdateChannel.Nightly, now.AddHours(4)), "Nightly channel did not check after 4 hours");
            notice.Shown("1.2.0-Nightly.1-aaaaaa", now, UpdateChannel.Nightly);
            Check(!notice.ShouldShow("1.2.0-Nightly.1-aaaaaa", now.AddHours(11)), "Nightly notice repeated within 12 hours");
            Check(notice.ShouldShow("1.2.0-Nightly.1-aaaaaa", now.AddHours(12)), "Nightly notice did not repeat after 12 hours");
            notice.Enabled = false;
            Check(!new UpdateNotice(folder).Enabled, "Turning automatic checks off was not remembered");
            notice.Enabled = true;
            Check(new UpdateNotice(folder).Enabled, "Turning automatic checks on was not remembered");
        }
        finally { try { Directory.Delete(folder, true); } catch (IOException) { } }
    }

    /// <summary>Upgrade feature toggles appear only when crossing the version that introduced them.</summary>
    private static void CheckUpgradeFeatures()
    {
        UpgradeFeature[] catalog = [
            new("1.2.0-Nightly.15", "F1", "D1", "input", "email_mixed", false),
            new("1.3.0", "F2", "D2", "input", "email_english", false),
        ];
        Check(UpgradeFeatures.Between("1.1.0", "1.2.0-Nightly.15-2ea0f8", catalog).Count == 1, "Crossing 1.2.0-Nightly.15 did not select F1");
        Check(UpgradeFeatures.Between("1.1.0", "1.2.0", catalog).Count == 1, "Upgrading stable 1.1.0 to 1.2.0 did not include 1.2.0-Nightly.15 feature");
        Check(UpgradeFeatures.Between("1.2.0-Nightly.15-2ea0f8", "1.2.0-Nightly.16-000000", catalog).Count == 0, "Already-passed feature appeared again");
        Check(UpgradeFeatures.Between(null, "1.2.0", catalog).Count == 0, "Fresh install offered upgrade features");
        Check(UpgradeFeatures.Between("1.1.0", "1.3.0", catalog).Count == 2, "Multi-version upgrade did not collect all crossed features");
    }

    /// <summary>Starting an update closes the notice card, and the settings hand off to the installer without freezing:
    /// an installer that quits first is a failure to retry, a window that shows up is a handoff. Private event names only.</summary>
    private static async Task CheckUpdateHandOff()
    {
        var release = new UpdateRelease("0.16.0", "", DateTimeOffset.UtcNow, 1, "http://127.0.0.1/", false);
        string startedName = @"Local\Featherkey.Verify.Started." + Guid.NewGuid().ToString("N");
        using (var started = new EventWaitHandle(false, EventResetMode.ManualReset, startedName))
        {
            var card = new UpdateCard(release, startedName);
            var closed = new TaskCompletionSource();
            card.Host.Closed += (_, _) => closed.TrySetResult();
            card.Host.AppWindow.Move(new PointInt32(-12000, -12000));
            card.Host.AppWindow.Show(false);
            started.Set();
            Check(await Task.WhenAny(closed.Task, Task.Delay(5000)) == closed.Task, "The update notice stayed open after the update started");
        }

        string shownName = @"Local\Featherkey.Verify.Shown." + Guid.NewGuid().ToString("N");
        string cmd = Path.Combine(Environment.SystemDirectory, "cmd.exe");
        var quits = new System.Diagnostics.ProcessStartInfo(cmd, "/d /c exit 1") { UseShellExecute = false, CreateNoWindow = true };
        var timer = System.Diagnostics.Stopwatch.StartNew();
        Check(!await UpdateService.HandOff(quits, shownName, TimeSpan.FromMinutes(1), CancellationToken.None), "An installer that quit counted as opened");
        Check(timer.Elapsed < TimeSpan.FromSeconds(20), "The settings waited out the limit after the installer quit");

        // Stays up about three seconds and then ends by itself.
        var stays = new System.Diagnostics.ProcessStartInfo(cmd, "/d /c ping -n 4 127.0.0.1 >nul") { UseShellExecute = false, CreateNoWindow = true };
        var handOff = UpdateService.HandOff(stays, shownName, TimeSpan.FromMinutes(1), CancellationToken.None);
        await Task.Delay(300);
        using (var shown = EventWaitHandle.OpenExisting(shownName)) shown.Set();
        Check(await Task.WhenAny(handOff, Task.Delay(2000)) == handOff && handOff.Result, "The settings did not hand off when the installer window showed");
    }

    private static async Task CaptureUpdateCard(string output)
    {
        var release = new UpdateRelease("0.16.0-beta.12", "", new DateTimeOffset(2026, 11, 5, 0, 0, 0, TimeSpan.Zero), 90_000_000, "http://127.0.0.1/", true);
        foreach (var theme in new[] { ElementTheme.Light, ElementTheme.Dark })
        {
            var card = new UpdateCard(release, @"Local\Featherkey.Verify.Capture." + Guid.NewGuid().ToString("N"));
            card.SetThemeForVerification(theme);
            card.Host.AppWindow.Move(new PointInt32(-12000, -12000));
            card.Host.AppWindow.Show(false);
            await Task.Delay(400);
            card.CaptureElement.UpdateLayout();
        }
    }

    public static async Task Run(string output)
    {
        string invalidNotes=Path.Combine(Path.GetTempPath(),"shanjie-notes-"+Guid.NewGuid().ToString("N")+".json");
        try
        {
            File.WriteAllText(invalidNotes,"{ not a catalog");
            Check(Models.ModelCatalog.CachedNotes(invalidNotes).Count==0,"An invalid notes cache must read as no notes");
        }
        finally { File.Delete(invalidNotes); }

        var upgrade = SetupStatus.Parse("""{"installed_version":"0.11.0","listed":true,"package_version":"0.12.0","registered32":true,"registered64":true,"target":"C:\\Program Files\\Featherkey"}""");
        Check(upgrade.Installed && upgrade.Listed && upgrade.Registered64 && upgrade.Registered32 && upgrade.Target == @"C:\Program Files\Featherkey", "Install status parsing failed");
        var fresh = SetupStatus.Parse("""{"installed_version":null,"listed":false,"package_version":"0.12.0","registered32":false,"registered64":false,"target":"C:\\Program Files\\Featherkey"}""");
        Check(!fresh.Installed && !fresh.Listed, "Fresh install status parsing failed");
        Check(SetupEvent.Parse("""{"stage":"Copy","status":"running","done":25,"total":600}""") is { Done: 25, Total: 600 }, "Progress line parsing failed");
        Check(SetupEvent.Parse("not json") is null && SetupEvent.Parse("""{"status":"started"}""") is null, "Malformed progress lines were accepted");
        var inUse = SetupEvent.Parse("""{"stage":"InUse","status":"succeeded","message":"","programs":["Google Chrome","Discord"]}""");
        Check(inUse is { Stage: SetupEvent.InUse, Programs: ["Google Chrome", "Discord"] }
            && SetupEvent.Parse("""{"stage":"InUse","status":"succeeded"}""") is { Programs.Count: 0 }, "Programs still using the input method were not read");
        _ = Controls.InUseNotice.Dialog(inUse!.Programs, false);
        // The online installer downloads exactly what the manager lists, by name and digest.
        string digest = new('a', 64);
        var needed = NeededModel.ParseList($$"""[{"release":"sj-lm-7-9.7m","filename":"bigram.sjlm","size":88467490,"sha256":"{{digest}}"}]""");
        Check(needed is [{ Release: "sj-lm-7-9.7m", Filename: "bigram.sjlm", Size: 88467490 }] && needed[0].Sha256 == digest && NeededModel.ParseList("[]").Count == 0, "Needed model list parsing failed");
        bool rejected = false;
        try { NeededModel.ParseList("""[{"release":"r","filename":"a","size":1,"sha256":"../x"}]"""); } catch (InvalidDataException) { rejected = true; }
        Check(rejected, "A needed model with an invalid digest was accepted");

        // Update ordering: a beta is newer than the stable release before it and older than its own stable release.
        string[] ascending = ["0.15.3", "0.15.4-beta.1", "0.15.4-beta.2", "0.15.4-beta.10", "0.15.4-Nightly.1-abcdef", "0.15.4-Nightly.2-123456", "0.15.4-nightly.3", "0.15.4-Nightly.3-000000", "0.15.4-Nightly.10-000000", "0.15.4-nightly.12", "0.15.4", "0.15.10", "0.16.0"];
        for (int i = 0; i < ascending.Length; i++)
            for (int j = 0; j < ascending.Length; j++)
                Check(Math.Sign(UpdateService.Compare(ascending[i], ascending[j])) == Math.Sign(i.CompareTo(j)), $"Version order wrong: {ascending[i]} vs {ascending[j]}");
        var running = UpdateService.RunningVersion();
        Check(System.Text.RegularExpressions.Regex.IsMatch(running, @"^\d+\.\d+\.\d+(-beta\.\d+|-[Nn]ightly\.\d+(-[0-9a-f]{6})?)?$"), $"Running version has an unexpected format: {running}");

        CheckUpdateNotice();
        CheckUpgradeFeatures();
        await CaptureUpdateCard(output);
        // After the captures, whose cards stay open: closing the last glass window would end this process.
        await CheckUpdateChannels();
        await CheckUpdateHandOff();

        // The update button must keep the themed style in every state; a null style falls back to the native button.
        var themed = Application.Current.Resources;
        foreach (var state in Enum.GetValues<UpdateState>())
        {
            var expected = (Style)themed[state is UpdateState.Available or UpdateState.Ready ? "SjAccentButton" : "SjTextButton"];
            Check(ReferenceEquals(MainWindow.ButtonStyle(state), expected), $"Update button is not themed in state {state}");
        }

        foreach (var theme in new[] { ElementTheme.Light, ElementTheme.Dark })
        {
            string suffix = theme == ElementTheme.Light ? "light" : "dark";
            var install = Open(false, theme);
            await Task.Delay(400);
            Check(!install.PrimaryEnabledForVerification, "Next was enabled before the install status loaded");
            install.ShowStatusErrorForVerification("找不到安裝程式的資料檔。");
            await Task.Delay(300);
            install.CaptureElement.UpdateLayout();
            install.ShowStatus(upgrade);
            Check(install.PrimaryEnabledForVerification && install.PrimaryForVerification == "更新", "Welcome page actions failed for upgrade");
            install.CaptureElement.UpdateLayout();
            install.ShowStatus(fresh);
            Check(install.PrimaryEnabledForVerification && install.PrimaryForVerification == "安裝", "Welcome page actions failed for fresh install");
            install.CaptureElement.UpdateLayout();

            install.Show(SetupWindow.Page.Progress);
            foreach (var line in new[] {
                """{"stage":"Download","status":"started","message":"","done":0,"total":280}""", """{"stage":"Download","status":"succeeded","message":""}""",
                """{"stage":"Verify","status":"started","message":""}""", """{"stage":"Verify","status":"succeeded","message":""}""",
                """{"stage":"Copy","status":"started","message":""}""", """{"stage":"Copy","status":"running","done":300,"total":600}""" })
                install.Apply(SetupEvent.Parse(line)!);
            Check(install.PrimaryForVerification == "", "Actions were available during the install");
            var steps = install.StepsForVerification;
            StepState State(string stage) => steps.Single(s => s.Stage == stage).State;
            Check(!steps.Any(s => s.Stage is "Register64" or "Register32") && steps.Any(s => s.Stage == "Register" && s.Label == "註冊輸入法"),
                "Registration must be a single combined step");
            Check(State("Download") == StepState.Succeeded && State("Verify") == StepState.Succeeded && State("Copy") == StepState.Running && State("Models") == StepState.Pending,
                "Step states did not follow progress");
            install.CaptureElement.UpdateLayout();
            install.Apply(SetupEvent.Parse("""{"stage":"Copy","status":"succeeded","message":""}""")!);
            install.Apply(SetupEvent.Parse("""{"stage":"Validate","status":"failed","message":"x64 安裝註冊校驗失敗。"}""")!);
            install.Apply(SetupEvent.Parse("""{"stage":"Rollback","status":"started","message":""}""")!);
            install.Finish(new(SetupOutcome.Failed, "安裝未完成，已回復安裝前狀態：x64 安裝註冊校驗失敗。\n紀錄：C:\\Program Files\\Featherkey\\.installer-recovery\\1"));
            Check(steps.Any(s => s.Stage == "Rollback" && s.State == StepState.Failed) && install.PrimaryForVerification == "關閉", "Failed install page failed");
            install.CaptureElement.UpdateLayout();

            var done = Open(false, theme);
            var doneTitle = (TextBlock)done.FindName("DoneTitle");
            done.ShowStatus(fresh);
            done.Finish(new(SetupOutcome.Succeeded, "已完成輕羽注音安裝，並設定登入後啟動常駐核心。"));
            Check(doneTitle.Text == "安裝完成", $"Fresh install title wrong: {doneTitle.Text}");
            Check(done.PrimaryForVerification == "開啟設定" && done.StepsForVerification.All(s => s.State == StepState.Pending), "Completed install page failed");
            done.CaptureElement.UpdateLayout();
            var hint = (TextBlock)done.FindName("DoneHint");
            Check(hint.Text.Length == 0, "Fresh install shows an upgrade restart hint");
            done.ShowStatus(upgrade);
            done.Finish(new(SetupOutcome.Succeeded, "已更新輕羽注音。"));
            Check(doneTitle.Text == "更新完成", $"Upgrade title wrong: {doneTitle.Text}");
            Check(hint.Text.Length == 0, "Update completion without in-use programs should not show a restart hint");
            done.Finish(new(SetupOutcome.Succeeded, "已更新輕羽注音。") { InUse = ["Chrome", "LINE", "Discord"] });
            Check(hint.Text.Contains("重開一次") && hint.Text.Contains("自動切換"), "Update completion with in-use programs is missing the handoff hint");
            done.Finish(new(SetupOutcome.Cancelled, "已取消。"));
            Check(hint.Text.Length == 0, "Cancelled update shows a restart hint");

            var uninstall = Open(true, theme);
            uninstall.ShowStatus(upgrade);
            Check(uninstall.PrimaryForVerification == "解除安裝", "Uninstall page actions failed");
            uninstall.CaptureElement.UpdateLayout();
            uninstall.Finish(new(SetupOutcome.Cancelled, "已取消系統管理員權限要求，沒有修改任何內容。"));
            Check(uninstall.PrimaryForVerification == "關閉", "Cancelled uninstall page failed");
            uninstall.CaptureElement.UpdateLayout();
        }
    }

    // Closing the last window ends the app, so every test window stays open until the run ends.
    private static readonly List<SetupWindow> windows = [];
    private static SetupWindow Open(bool uninstall, ElementTheme theme)
    {
        // Keep verification away from the user's windows and never activate the test surfaces.
        var window = new SetupWindow(uninstall);
        window.AppWindow.Move(new PointInt32(-12000, -12000)); window.AppWindow.Show(false);
        window.SetThemeForVerification(theme);
        windows.Add(window);
        return window;
    }
}
