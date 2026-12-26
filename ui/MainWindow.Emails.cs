using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Shanjie_UI.Models;

namespace Shanjie_UI;

public sealed partial class MainWindow
{
    private async void ManageEmails(object sender, RoutedEventArgs args)
    {
        try
        {
            string folder = Path.GetDirectoryName(ProfileStore.Path)!;
            string path = Path.Combine(folder, "emails.txt");
            string[] addresses = File.Exists(path) ? File.ReadAllLines(path) : [];
            if (addresses.Length == 0)
            {
                await ShowDialog(new DialogWindow("已記住的信箱", "尚未記住任何信箱。") { CloseButtonText = "關閉" });
                return;
            }
            var list = new ListView { ItemsSource = addresses, SelectionMode = ListViewSelectionMode.Multiple, MaxHeight = 360 };
            var dialog = new DialogWindow("已記住的信箱", list)
            {
                PrimaryButtonText = "刪除所選",
                SecondaryButtonText = "全部清除",
                CloseButtonText = "取消",
                IsPrimaryButtonEnabled = false
            };
            list.SelectionChanged += (_, _) => dialog.IsPrimaryButtonEnabled = list.SelectedItems.Count > 0;
            var result = await ShowDialog(dialog);
            if (result == DialogResult.None) return;
            var remove = result == DialogResult.Primary ? list.SelectedItems.Cast<string>().ToHashSet() : addresses.ToHashSet();
            if (result == DialogResult.Secondary && await ShowDialog(new DialogWindow("清除所有信箱？", "清除後無法復原。")
            { PrimaryButtonText = "清除", CloseButtonText = "取消" }) != DialogResult.Primary) return;
            using (var guard = File.Open(Path.Combine(folder, "emails.lock"), FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None))
            {
                string temp = Path.Combine(folder, "emails.tmp");
                File.WriteAllLines(temp, File.ReadAllLines(path).Where(s => !remove.Contains(s)));
                File.Move(temp, path, true);
            }
            Interop.Native.Check(Interop.Native.sj_email_list_changed());
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or InvalidOperationException or InvalidDataException)
        {
            await ShowDialog(new DialogWindow("無法更新信箱清單", "請稍後再試。") { CloseButtonText = "關閉" });
        }
    }
}
