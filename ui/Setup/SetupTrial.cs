using Shanjie_UI.Models;
namespace Shanjie_UI.Setup;

/// <summary>
/// The try box of the initial setup types with the real input method, which reads profile.ini, so trying an answer writes
/// the draft there for a while. The file as it was waits in <see cref="SnapshotPath"/> (empty: there was none) until the
/// answers are applied or given up; one left by a closed or crashed window is put back at the next start.
/// </summary>
internal sealed class SetupTrial
{
    internal static string SnapshotPath => ProfileStore.Path + ".before-setup-try";
    internal static bool Pending => File.Exists(SnapshotPath);
    string? shown;

    /// Types with this draft from now on. The same draft again writes nothing.
    internal void Show(string profile)
    {
        if (profile == shown) return;
        if (!Pending) Snapshot();
        ProfileStore.Save(profile);
        shown = profile;
    }
    /// Moved into place whole, so a half-written copy can never be taken for the person's file.
    static void Snapshot()
    {
        string temporary = SnapshotPath + ".tmp";
        Directory.CreateDirectory(Path.GetDirectoryName(temporary)!);
        if (File.Exists(ProfileStore.Path)) File.Copy(ProfileStore.Path, temporary, overwrite: true);
        else File.WriteAllBytes(temporary, []);
        File.Move(temporary, SnapshotPath, overwrite: true);
    }
    /// The file as it was before the first try; null when there was none.
    internal static string? Original => !Pending ? File.Exists(ProfileStore.Path) ? ProfileStore.Path : null : new FileInfo(SnapshotPath).Length > 0 ? SnapshotPath : null;
    internal void Keep() { File.Delete(SnapshotPath); shown = null; }
    /// The exact file comes back, apart from the pointer to a personal dictionary that gained a word during the try.
    internal void Restore()
    {
        shown = null;
        if (!Pending) return;
        string words = Dictionary();
        ProfileStore.Restore(SnapshotPath);
        if (words.Length == 0 || words == Dictionary()) return;
        var document = ProfileStore.Load(); document.Set("input", "dictionary", words);
        ProfileStore.Save(document.ToString());
    }
    /// Empty until a first word is saved; an empty name in the file would not be a valid one.
    internal static string Dictionary() => ProfileStore.Load().Read("input", "dictionary", "");
}
