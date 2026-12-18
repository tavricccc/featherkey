using Microsoft.UI.Xaml.Controls;
namespace Shanjie_UI.Controls;

/// <summary>After an install, update or uninstall: the programs that still have the old input method files loaded.</summary>
public sealed partial class InUseNotice : UserControl
{
    private InUseNotice(string message, IReadOnlyList<string> programs)
    {
        InitializeComponent();
        Message.Text = message;
        Programs.ItemsSource = programs;
    }

    internal static DialogWindow Dialog(IReadOnlyList<string> programs, bool uninstalled)
    {
        var (title, message) = uninstalled
            ? ("這些程式還在使用輕羽注音", "關閉這些程式後，剩下的檔案會在下次登入或重新開機時刪除。")
            : ("這些程式還在使用舊版", "程式閒置時通常會自動換成新版，沒換的話請重新開啟該程式。全部關閉後，舊版檔案會在下次登入或重新開機時清除。");
        return new DialogWindow(title, new InUseNotice(message, programs)) { PrimaryButtonText = "知道了", DefaultButton = DialogResult.Primary };
    }
}
