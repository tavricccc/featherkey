using Microsoft.UI.Xaml.Controls;
namespace Shanjie_UI.Controls;

/// <summary>After an install, update or uninstall: the programs that still have the old input method files loaded.</summary>
public sealed partial class InUseNotice : UserControl
{
    private InUseNotice(string message, IReadOnlyList<string> programs)
    {
        InitializeComponent();
        Message.Text = message;
        // The parsed read-only collection cannot be projected as a WinRT ItemsSource under Native AOT.
        foreach (var program in programs) Programs.Items.Add(program);
    }

    internal static DialogWindow Dialog(IReadOnlyList<string> programs, bool uninstalled)
    {
        var (title, message) = uninstalled
            ? ("這些程式還在使用輕羽注音", "關閉後，剩下的檔案會在下次登入或重新開機時刪除。")
            : ("這些程式還在使用舊版", "閒置時通常會自動換成新版，沒換就重新開啟該程式。\n全部關閉後，舊檔會在下次登入或重新開機時清除。");
        return new DialogWindow(title, new InUseNotice(message, programs)) { PrimaryButtonText = "知道了", DefaultButton = DialogResult.Primary };
    }
}
