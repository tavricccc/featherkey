using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
namespace Shanjie_UI.Setup;

/// <summary>`featherkey-manager install-status`: read unelevated before anything changes.</summary>
internal sealed record SetupStatus(string PackageVersion, string? InstalledVersion, bool Registered64, bool Registered32, bool Listed, string Target)
{
    internal static SetupStatus Parse(string json)
    {
        using var document = JsonDocument.Parse(json);
        var root = document.RootElement;
        static bool Flag(JsonElement root, string name) => root.TryGetProperty(name, out var value) && (value.ValueKind == JsonValueKind.True || (value.ValueKind == JsonValueKind.Number && value.GetUInt32() != 0));
        static string? Text(JsonElement root, string name) => root.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;
        return new(Text(root, "package_version") ?? throw new InvalidDataException("安裝狀態缺少版本。"), Text(root, "installed_version"),
            Flag(root, "registered64"), Flag(root, "registered32"), Flag(root, "listed"), Text(root, "target") ?? "");
    }
    internal bool Installed => InstalledVersion is not null;
}

/// <summary>A built-in model file to download before installing (`featherkey-manager models-needed`).</summary>
internal sealed record NeededModel(string Release, string Filename, long Size, string Sha256)
{
    internal static IReadOnlyList<NeededModel> ParseList(string json)
    {
        using var document = JsonDocument.Parse(json);
        return document.RootElement.EnumerateArray().Select(item =>
        {
            string Text(string name) => item.GetProperty(name).GetString() ?? throw new InvalidDataException($"模型清單缺少 {name}。");
            string sha = Text("sha256");
            if (sha.Length != 64 || !sha.All(Uri.IsHexDigit)) throw new InvalidDataException("模型清單的 SHA-256 不合法。");
            return new NeededModel(Text("release"), Text("filename"), item.GetProperty("size").GetInt64(), sha);
        }).ToList();
    }
}

/// <summary>One JSON line from the installer's progress pipe.</summary>
internal sealed record SetupEvent(string Stage, string Status, string Message, int? Done, int? Total)
{
    /// <summary>The stage that lists <see cref="Programs"/>; it is not a step of its own.</summary>
    internal const string InUse = "InUse";
    /// <summary>Names of the programs that still have the replaced or removed input method DLL loaded.</summary>
    internal IReadOnlyList<string> Programs { get; init; } = [];

    internal static SetupEvent? Parse(string line)
    {
        try
        {
            using var document = JsonDocument.Parse(line);
            var root = document.RootElement;
            string Text(string name) => root.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() ?? "" : "";
            int? Number(string name) => root.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.Number ? value.GetInt32() : null;
            string stage = Text("stage");
            return stage.Length == 0 ? null : new(stage, Text("status"), Text("message"), Number("done"), Number("total"))
            {
                Programs = root.TryGetProperty("programs", out var programs) && programs.ValueKind == JsonValueKind.Array
                    ? [.. programs.EnumerateArray().Where(p => p.ValueKind == JsonValueKind.String).Select(p => p.GetString()!)] : [],
            };
        }
        catch (JsonException) { return null; }
    }
}

internal enum StepState { Pending, Running, Succeeded, Failed }

internal sealed partial class SetupStep(string stage, string label) : ObservableObject
{
    internal string Stage { get; } = stage;
    public string Label { get; } = label;
    private StepState state;
    internal StepState State
    {
        get => state;
        set { if (SetProperty(ref state, value)) { OnPropertyChanged(nameof(Glyph)); OnPropertyChanged(nameof(Opacity)); OnPropertyChanged(nameof(IsRunning)); OnPropertyChanged(nameof(ShowsGlyph)); } }
    }
    // Segoe Fluent Icons: circle, check, error; a running step shows a ProgressRing instead.
    public string Glyph => state switch { StepState.Succeeded => "", StepState.Failed => "", _ => "" };
    public bool IsRunning => state == StepState.Running;
    public bool ShowsGlyph => !IsRunning;
    public double Opacity => state == StepState.Pending ? 0.5 : 1;
}

internal static class SetupStages
{
    internal static readonly (string Stage, string Label)[] Install =
    [
        (Download, "下載模型"), ("Verify", "校驗安裝包"), ("Copy", "複製檔案"), ("Models", "放置模型"), ("Checkpoint", "保存目前狀態"),
        ("Register64", "註冊 64 位元輸入法"), ("Register32", "註冊 32 位元輸入法"), ("Profiles", "更新輸入法清單"),
        ("LaunchPaths", "更新啟動路徑"), ("AppEntry", "登記到已安裝的應用程式"), ("Login", "設定登入時啟動核心"),
        ("Validate", "校驗安裝結果"), ("Cleanup", "清除舊版本"), (Runtime, "啟動常駐核心"),
    ];
    internal static readonly (string Stage, string Label)[] Uninstall =
    [
        ("Stop", "停止常駐核心與登入啟動"), ("Unregister", "移除輸入法註冊"), ("Remove", "移除程式檔案"), ("Data", "處理個人資料"),
    ];
    /// <summary>The unelevated follow-up that starts the core once the elevated part reports success.</summary>
    internal const string Runtime = "Runtime";
    /// <summary>The window's own step before the manager: downloading the built-in models the package leaves out.</summary>
    internal const string Download = "Download";
    internal static string Label(string stage) => stage switch
    {
        "Rollback" => "回復安裝前狀態",
        "LegacyPermissions" => "修復舊版權限",
        _ => Install.Concat(Uninstall).FirstOrDefault(s => s.Stage == stage).Label ?? stage,
    };
}
