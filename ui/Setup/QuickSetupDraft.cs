using Shanjie_UI.Interop;
using Shanjie_UI.Models;
namespace Shanjie_UI.Setup;

internal enum OutputChoice { Traditional, Simplified, Zhuyin }
internal enum FuzzyChoice { None, Nasal, Retroflex, Both, Own }
internal enum PackChoice { All, None, Own }

/// <summary>
/// The answers about symbols, choosing words and the look. Where a person's own combination is none of the offered
/// ones, "keep it" forgets the answer, so their values stay exactly as they were.
/// </summary>
internal sealed partial class QuickSetupDraft
{
    const string Engine = "engine", Input = "input", Marks = "punctuation", Look = "appearance";
    /// `[punctuation]` mask bits: Shift with each of "`1234567890-=[]\;',./", in that order (shared/src/profile.rs).
    internal const int MarkExclamation = 1 << 1, MarkQuestion = 1 << 20;
    const int CommonMarks = MarkExclamation | MarkQuestion | 1 << 9 | 1 << 10 | 1 << 16, UpstreamHalfMarks = 0x006099FF;
    static readonly string[] SoundPairs = ["fuzzy_en_eng", "fuzzy_zh_z", "fuzzy_ch_c", "fuzzy_sh_s"];
    static readonly string[] Packs = ["acg_pack", "it_pack", "beauty_pack", "meme_pack", "quote_pack", "medical_pack", "legal_pack"];

    void Forget(string section, params string[] keys) { foreach (string key in keys) choices.Remove((section, key)); }

    internal bool IsShuangpin => Keyboard == 5;
    /// Double Pinyin and continuous pinyin keep their list open while typing and send what is picked from it.
    internal bool ListStaysOpen => Keyboard is 5 or 6;

    /// `shortcuts.shift_side`: both, left only, right only.
    internal int ShiftSide { get => Math.Clamp(Current.Number("shortcuts", "shift_side", 0), 0, 2); set => Set("shortcuts", "shift_side", value); }
    internal bool CjkSpacing { get => Current.Flag(Input, "cjk_spacing", false); set => Set(Input, "cjk_spacing", value); }

    /// `Document::text_output`: Zhuyin-only output works on the Zhuyin keyboards and wins there.
    internal OutputChoice Output
    {
        get => OutputOf(Current);
        set
        {
            if (value == OutputChoice.Zhuyin) { Forget(Input, "zhuyin_only", "simplified_output"); return; }
            if (IsZhuyin) Set(Input, "zhuyin_only", false);
            Set(Input, "simplified_output", value == OutputChoice.Simplified);
        }
    }
    OutputChoice OutputOf(ProfileDocument d) => IsZhuyin && d.Flag(Input, "zhuyin_only", false) ? OutputChoice.Zhuyin : d.Flag(Input, "simplified_output", false) ? OutputChoice.Simplified : OutputChoice.Traditional;
    internal bool StartsZhuyinOnly => OutputOf(Starting) == OutputChoice.Zhuyin;

    /// The symbol widths are the Zhuyin keyboards' (`half_punct_mask` and `windows_full_punct_mask` in shared/src/profile.rs):
    /// the Windows template starts half-width and lists the full-width keys, the upstream one the other way round.
    /// The list of keys a person ticked is theirs; answering only switches it on or off.
    internal bool MarksFull
    {
        get => WindowsInteraction ? FullMarks(Current) != 0 : !Current.Flag(Marks, "half_punct", false);
        set
        {
            if (!WindowsInteraction) { Set(Marks, "half_punct", !value); return; }
            Set(Marks, "windows_custom_punct", value);
            if (value && Starting.Number(Marks, "windows_full_punct_mask", 0) == 0) Set(Marks, "windows_full_punct_mask", CommonMarks);
            else Forget(Marks, "windows_full_punct_mask");
        }
    }
    static int FullMarks(ProfileDocument d) => d.Flag(Marks, "windows_custom_punct", false) ? d.Number(Marks, "windows_full_punct_mask", 0) : 0;
    internal bool OwnMarks => WindowsInteraction
        ? Starting.Number(Marks, "windows_full_punct_mask", 0) is not (0 or CommonMarks)
        : Starting.Number(Marks, "half_punct_mask", UpstreamHalfMarks) != UpstreamHalfMarks;
    internal bool MarkIsFull(int mark) => WindowsInteraction
        ? (FullMarks(Current) & mark) != 0
        : MarksFull || (Current.Number(Marks, "half_punct_mask", UpstreamHalfMarks) & mark) == 0;

    internal bool Horizontal { get => Current.Read("candidates", "layout", "vertical") == "horizontal"; set => Set("candidates", "layout", value ? "horizontal" : "vertical"); }
    internal bool Associations { get => Current.Flag(Input, "associations", false); set => Set(Input, "associations", value); }

    internal FuzzyChoice Fuzzy
    {
        get => FuzzyOf(Current);
        set
        {
            if (value == FuzzyChoice.Own) { Forget(Engine, SoundPairs); return; }
            for (int i = 0; i < SoundPairs.Length; i++) Set(Engine, SoundPairs[i], value == FuzzyChoice.Both || value == (i == 0 ? FuzzyChoice.Nasal : FuzzyChoice.Retroflex));
        }
    }
    static FuzzyChoice FuzzyOf(ProfileDocument d) => SoundPairs.Select((key, i) => d.Flag(Engine, key, false) ? 1 << i : 0).Sum() switch
    {
        0 => FuzzyChoice.None,
        0b0001 => FuzzyChoice.Nasal,
        0b1110 => FuzzyChoice.Retroflex,
        0b1111 => FuzzyChoice.Both,
        _ => FuzzyChoice.Own,
    };
    internal bool OwnFuzzy => FuzzyOf(Starting) == FuzzyChoice.Own;

    internal PackChoice PackUse
    {
        get => PacksOf(Current);
        set { if (value == PackChoice.Own) Forget(Engine, Packs); else foreach (string pack in Packs) Set(Engine, pack, value == PackChoice.All); }
    }
    static PackChoice PacksOf(ProfileDocument d) => Packs.Count(pack => d.Flag(Engine, pack, true)) switch { 0 => PackChoice.None, var on when on == Packs.Length => PackChoice.All, _ => PackChoice.Own };
    internal bool OwnPacks => PacksOf(Starting) == PackChoice.Own;

    internal int Theme { get => Math.Clamp(Current.Number(Look, "theme", 0), 0, 2); set => Set(Look, "theme", value); }
    /// `accent` as stored and its colour; the colour only counts for "custom".
    internal (string Mode, string Color) Accent
    {
        get => AccentOf(Current);
        set { Set(Look, "accent", value.Mode); if (value.Mode == "custom") Set(Look, "accent_color", value.Color); else Forget(Look, "accent_color"); }
    }
    static (string, string) AccentOf(ProfileDocument d) => d.Read(Look, "accent", "default") is "custom" ? ("custom", d.Read(Look, "accent_color", "#5874C9").ToUpperInvariant()) : (d.Read(Look, "accent", "default"), "");
    internal (string Mode, string Color) StartingAccent => AccentOf(Starting);
    internal int FontSize { get => FontSizeOf(Current); set => Set(Look, "font_size", value); }
    static int FontSizeOf(ProfileDocument d) => Math.Clamp(d.Number(Look, "font_size", 16), 14, 32);
    internal int StartingFontSize => FontSizeOf(Starting);
    internal int GlassTint { get => GlassTintOf(Current); set => Set(Look, "glass_tint", value); }
    static int GlassTintOf(ProfileDocument d) => Math.Clamp(d.Number(Look, "glass_tint", 42), 0, 100);
    internal int StartingGlassTint => GlassTintOf(Starting);
}
