using System.Text.RegularExpressions;

namespace Shanjie_UI.Setup;

internal static class UpgradeNotes
{
    internal static string Between(string markdown, string installed, string package)
    {
        if (!Version.TryParse(installed.Split('-')[0], out _) ||
            !Version.TryParse(package.Split('-')[0], out _)) return "";
        var result = new List<string>();
        foreach (string section in Regex.Split(markdown, @"(?m)^## ").Skip(1))
        {
            string[] lines = section.Split('\n');
            string version = lines[0].Split('（')[0].Trim();
            if (!Version.TryParse(version.Split('-')[0], out _) ||
                UpdateService.Compare(version, installed) <= 0 ||
                UpdateService.Compare(version, package) > 0) continue;
            string body = string.Join("\n", lines.Skip(1).Where(line => !line.StartsWith("詳見 ["))).Trim();
            if (body.Length > 0) result.Add($"## {version}\n\n{body}");
        }
        return string.Join("\n\n", result);
    }

    internal static string Read(SetupStatus status)
    {
        if (status.InstalledVersion is not string installed) return "";
        using var stream = typeof(UpgradeNotes).Assembly.GetManifestResourceStream("Setup.Changelog.md");
        if (stream is null) return "";
        using var reader = new StreamReader(stream);
        return Between(reader.ReadToEnd(), installed, status.PackageVersion);
    }
}
