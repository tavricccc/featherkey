using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Windows.UI.Text;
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

internal sealed partial class SetupStep(string stage, string label, params string[] matches) : ObservableObject
{
    internal string Stage { get; } = stage;
    internal IReadOnlyList<string> Matches { get; } = matches.Length > 0 ? matches : [stage];
    public string Label { get; } = label;
    private StepState state;
    private string detail = "";

    internal bool Covers(string stage) => Matches.Contains(stage, StringComparer.Ordinal);

    internal StepState State
    {
        get => state;
        set
        {
            if (!SetProperty(ref state, value)) return;
            OnPropertyChanged(nameof(Opacity));
            OnPropertyChanged(nameof(IsRunning));
            OnPropertyChanged(nameof(PendingVisibility));
            OnPropertyChanged(nameof(SucceededVisibility));
            OnPropertyChanged(nameof(FailedVisibility));
            OnPropertyChanged(nameof(LabelWeight));
            if (value != StepState.Running) Detail = "";
        }
    }

    public string Detail
    {
        get => detail;
        internal set
        {
            if (SetProperty(ref detail, value)) OnPropertyChanged(nameof(DetailVisibility));
        }
    }

    public bool IsRunning => state == StepState.Running;
    public Visibility PendingVisibility => state == StepState.Pending ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SucceededVisibility => state == StepState.Succeeded ? Visibility.Visible : Visibility.Collapsed;
    public Visibility FailedVisibility => state == StepState.Failed ? Visibility.Visible : Visibility.Collapsed;
    public Visibility DetailVisibility => detail.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
    public FontWeight LabelWeight => state == StepState.Running ? FontWeights.SemiBold : FontWeights.Normal;
    public double Opacity => state == StepState.Pending ? 0.48 : 1;
}

internal static class SetupStages
{
    internal static readonly (string Stage, string Label, string[] Matches)[] Install =
    [
        ("Verify", "校驗安裝包", ["Verify"]),
        ("Copy", "複製程式檔案", ["Copy"]),
        ("Models", "準備語言模型", ["Models"]),
        ("Register", "註冊輸入法", ["Checkpoint", "Register"]),
        ("System", "更新系統設定", ["Profiles", "LaunchPaths", "AppEntry", "Login"]),
        ("Validate", "驗證並清除舊版", ["Validate", "Cleanup"]),
        (Runtime, "啟動常駐核心", [Runtime]),
    ];
    internal static readonly (string Stage, string Label, string[] Matches)[] Uninstall =
    [
        ("Stop", "停止常駐核心與登入啟動", ["Stop"]),
        ("Unregister", "移除輸入法註冊", ["Unregister"]),
        ("Remove", "移除程式檔案", ["Remove"]),
        ("Data", "處理個人資料", ["Data"]),
    ];
    /// <summary>The unelevated follow-up that starts the core once the elevated part reports success.</summary>
    internal const string Runtime = "Runtime";
    /// <summary>The window's own step before the manager: downloading the built-in models the package leaves out.</summary>
    internal const string Download = "Download";
    internal static string Label(string stage) => stage switch
    {
        Download => "下載模型",
        "Rollback" => "回復安裝前狀態",
        "LegacyPermissions" => "修復舊版權限",
        _ => Install.Concat(Uninstall).FirstOrDefault(s => s.Stage == stage || s.Matches.Contains(stage)).Label ?? stage,
    };
}
