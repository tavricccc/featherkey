using CommunityToolkit.Mvvm.ComponentModel;
namespace Shanjie_UI.Models;
/// One key of the `[punctuation] half_punct_mask`, in upstream's bit order.
public sealed partial class PunctuationKey(string key, string label) : ObservableObject
{
    public string Key => key;
    [ObservableProperty] public partial string Label { get; set; } = label;
    [ObservableProperty] public partial bool IsOn { get; set; }
    [ObservableProperty] public partial bool Available { get; set; } = true;
    // Both punctuation policies use the core's keycap bit order.
    internal const int ShiftKeyCount = 21;
    internal static readonly (string Keycap, string Half)[] Bindings = [
        ("`", "~"), ("1", "!"), ("2", "@"), ("3", "#"), ("4", "$"), ("5", "%"), ("6", "^"),
        ("7", "&"), ("8", "*"), ("9", "("), ("0", ")"), ("-", "_"), ("=", "+"), ("[", "{"),
        ("]", "}"), ("\\", "|"), (";", ":"), ("'", "\""), (",", "<"), (".", ">"), ("/", "?"),
        ("`", "`"), ("=", "="), ("[", "["), ("]", "]"), ("\\", "\\"), ("'", "'"),
    ];

    internal static bool AvailableForLayout(int bit, bool eten) => !eten || bit is not (22 or 26);

    public static PunctuationKey[] HalfWidthRow() => Bindings.Select((key, bit) =>
        new PunctuationKey($"half_{bit}", bit < ShiftKeyCount ? $"{key.Half}  Shift＋{key.Keycap}" : key.Half)
    ).ToArray();
}

public sealed partial class SymbolWidthKey(int bit, string keycap, string half) : ObservableObject
{
    public int Bit { get; } = bit;
    public string Keycap { get; } = keycap;
    public string Half { get; } = half;
    public string Full { get; } = ((char)(half[0] + 0xfee0)).ToString();
    public string Shortcut => Bit < PunctuationKey.ShiftKeyCount ? $"Shift＋{Keycap}" : Keycap;
    public string Glyph => Wide ? Full : Half;
    public string AccessibleLabel => $"{Shortcut} {Glyph}（{(Wide ? "全形" : "半形")}）";

    [ObservableProperty, NotifyPropertyChangedFor(nameof(Glyph)), NotifyPropertyChangedFor(nameof(AccessibleLabel))]
    public partial bool Wide { get; set; }
}
