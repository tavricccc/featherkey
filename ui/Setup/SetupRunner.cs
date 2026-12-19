using System.Diagnostics;
using System.IO.Pipes;
using System.Security.Cryptography;
using System.Text;
namespace Shanjie_UI.Setup;

internal enum SetupOutcome { Succeeded, Cancelled, Failed }
internal sealed record SetupResult(SetupOutcome Outcome, string Message)
{
    /// <summary>Programs to reopen or close before the old input method files can go.</summary>
    internal IReadOnlyList<string> InUse { get; init; } = [];
    /// <summary>Best-effort post-install warnings (such as stderr from starting the core) kept separate from the routine summary.</summary>
    internal string Warnings { get; init; } = "";
}

/// <summary>
/// Runs featherkey-manager unelevated, as install.cmd does: it asks for UAC itself, and only its
/// unelevated half can start the user's core afterwards. The elevated half reports steps over
/// a pipe this window owns; the window never runs elevated.
/// </summary>
internal static class SetupRunner
{
    internal static string Manager => Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "tools", "featherkey-manager.exe"));

    private static ProcessStartInfo Start(string arguments) => new(Manager, arguments)
    {
        UseShellExecute = false, CreateNoWindow = true,
        RedirectStandardOutput = true, RedirectStandardError = true,
        StandardOutputEncoding = Encoding.UTF8, StandardErrorEncoding = Encoding.UTF8,
    };

    internal static async Task<SetupStatus> Status()
    {
        using var process = Process.Start(Start("install-status")) ?? throw new InvalidOperationException("無法啟動安裝工具。");
        var output = process.StandardOutput.ReadToEndAsync();
        var error = process.StandardError.ReadToEndAsync();
        await process.WaitForExitAsync();
        if (process.ExitCode != 0) throw new InvalidDataException((await error).Trim());
        return SetupStatus.Parse(await output);
    }

    /// <summary>`models-needed`: the built-in model files neither the package nor the current install supplies.</summary>
    internal static async Task<IReadOnlyList<NeededModel>> ModelsNeeded()
    {
        using var process = Process.Start(Start("models-needed")) ?? throw new InvalidOperationException("無法啟動安裝工具。");
        var output = process.StandardOutput.ReadToEndAsync();
        var error = process.StandardError.ReadToEndAsync();
        await process.WaitForExitAsync();
        if (process.ExitCode != 0) throw new InvalidDataException((await error).Trim());
        return NeededModel.ParseList(await output);
    }

    /// <param name="models">Where <see cref="ModelsNeeded"/> files were downloaded, named by SHA-256; null when nothing was.</param>
    internal static Task<SetupResult> Install(Action<SetupEvent> report, string? models = null) =>
        Run($"--elevate install{(models is null ? "" : $" --models \"{models}\"")}", report, true);
    internal static Task<SetupResult> Uninstall(bool deleteUserData, Action<SetupEvent> report) =>
        Run($"--elevate uninstall {(deleteUserData ? "--delete-user-data" : "--keep-user-data")}", report, false);

    /// <summary>
    /// Adds a downloaded package in <paramref name="folder"/> to the install folder. Isolated verification keeps
    /// the machine-wide folder inside the test profile, so it runs without UAC.
    /// </summary>
    internal static Task<SetupResult> AddModel(string folder) =>
        Run($"{Elevate}model-add \"{folder}\"", _ => { }, false);
    /// <summary>Deletes a package from the install folder.</summary>
    internal static Task<SetupResult> RemoveModel(string id) => Run($"{Elevate}model-remove {id}", _ => { }, false);
    private static string Elevate => Environment.GetEnvironmentVariable("SHANJIE_TEST_PROFILE") == "1" ? "" : "--elevate ";

    private static async Task<SetupResult> Run(string arguments, Action<SetupEvent> report, bool runtime)
    {
        string name = "ShanjieSetup-" + RandomNumberGenerator.GetHexString(32, true);
        // One instance, so nothing else can take the name once the window owns it.
        using var pipe = new NamedPipeServerStream(name, PipeDirection.In, 1, PipeTransmissionMode.Byte, PipeOptions.Asynchronous);
        using var process = Process.Start(Start($"{arguments} --progress \\\\.\\pipe\\{name}")) ?? throw new InvalidOperationException("無法啟動安裝工具。");
        var output = process.StandardOutput.ReadToEndAsync();
        var error = process.StandardError.ReadToEndAsync();
        var exited = process.WaitForExitAsync();
        SetupEvent? result = null;
        IReadOnlyList<string> inUse = [];
        using (var stop = new CancellationTokenSource())
        {
            // UAC declined or a failure before elevation: the manager exits without connecting.
            var connected = pipe.WaitForConnectionAsync(stop.Token);
            if (await Task.WhenAny(connected, exited) == connected && connected.IsCompletedSuccessfully)
            {
                using var reader = new StreamReader(pipe, Encoding.UTF8);
                while (await reader.ReadLineAsync() is { } line)
                {
                    if (SetupEvent.Parse(line) is not { } item) continue;
                    if (item.Stage == SetupEvent.InUse) { inUse = item.Programs; continue; }
                    if (item.Stage == "Result") result = item;
                    report(item);
                }
            }
            else stop.Cancel();
            try { await connected; } catch (OperationCanceledException) { } catch (IOException) { }
        }
        if (runtime && result?.Status == "succeeded") report(new(SetupStages.Runtime, "started", "", null, null));
        await exited;
        string stdout = (await output).Trim(), stderr = (await error).Trim();
        if (result?.Status == "cancelled") return new(SetupOutcome.Cancelled, result.Message);
        if (process.ExitCode == 0 && result?.Status == "succeeded")
        {
            if (runtime) report(new(SetupStages.Runtime, "succeeded", stdout, null, null));
            // Keep routine stdout summary separate from best-effort warnings on stderr.
            string notes = string.Join("\n", stdout.Split('\n').Select(l => l.Trim()).Where(l => l.Length > 0 && !result.Message.Contains(l)));
            string summary = notes.Length == 0 ? result.Message : result.Message + "\n" + notes;
            return new(SetupOutcome.Succeeded, summary) { InUse = inUse, Warnings = stderr };
        }
        // ERROR_CANCELLED from ShellExecuteEx: the user declined the UAC prompt.
        if (result is null && stderr.Contains("0x800704C7", StringComparison.OrdinalIgnoreCase))
            return new(SetupOutcome.Cancelled, "已取消系統管理員權限要求，沒有修改任何內容。");
        string message = result?.Status == "failed" ? result.Message : stderr.Length > 0 ? stderr : stdout;
        return new(SetupOutcome.Failed, message.Length > 0 ? message : $"安裝工具結束碼 {process.ExitCode}。");
    }
}
