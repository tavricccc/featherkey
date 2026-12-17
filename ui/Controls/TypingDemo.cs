using System.Numerics;
using Microsoft.UI.Composition;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Shanjie_UI.Setup;
using Windows.UI;
namespace Shanjie_UI.Controls;

/// <summary>
/// A small looping scene of typing: an App's text field with its composition and caret, the candidate window in the
/// palette and proportions of `windows/src/candidate.rs`, and the key just pressed. Plain XAML elements on a timer;
/// the movement between frames is composition animation: the window opens from the caret side as the real one does,
/// the selection glides, a new page settles in, the 中／A indicator pops and a commit lands in the text.
/// With Windows animations off it holds the script's key frame and does not tick.
/// </summary>
public sealed partial class TypingDemo : UserControl
{
    internal static bool Animated => Motion.Animated;
    const double ItemHeight = 24, WordSize = 14;
    readonly TextBlock done, before, changed, rest, after;
    readonly TextBlock keyText = new() { FontSize = 12, FontWeight = FontWeights.SemiBold, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
    readonly TextBlock caption = new() { FontSize = 12, VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis };
    readonly Rectangle caret = new() { Width = 1.5, Height = 18, Margin = new Thickness(1, 0, 1, 0), VerticalAlignment = VerticalAlignment.Center };
    readonly Border field = new() { CornerRadius = new CornerRadius(8), BorderThickness = new Thickness(1), Padding = new Thickness(10, 0, 10, 0), VerticalAlignment = VerticalAlignment.Top };
    readonly Border keycap = new() { MinWidth = 30, Height = 24, CornerRadius = new CornerRadius(6), BorderThickness = new Thickness(1), Padding = new Thickness(8, 0, 8, 0) };
    readonly Canvas floating = new() { IsHitTestVisible = false };
    readonly Grid stage = new();
    readonly Border keyboardArea = new() { Margin = new Thickness(0, 10, 0, 0), Visibility = Visibility.Collapsed };
    MiniKeyboard? keyboard;
    KeyFace? face;
    readonly Border surface = new() { BorderThickness = new Thickness(0.5), Padding = new Thickness(3), Visibility = Visibility.Collapsed };
    readonly Border mode = new() { Width = 28, Height = 28, CornerRadius = new CornerRadius(8), BorderThickness = new Thickness(0.5), Visibility = Visibility.Collapsed };
    readonly TextBlock modeText = new() { FontSize = 13, FontWeight = FontWeights.SemiBold, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
    readonly Microsoft.UI.Dispatching.DispatcherQueueTimer timer;
    DemoScript? script;
    DemoFrame? previous;
    int index;
    string shownKey = "";

    /// <param name="scale">The size of the text field; the introduction's scenes are larger than a question's.</param>
    internal TypingDemo(double scale = 1)
    {
        IsTabStop = false;
        done = Text(scale); before = Text(scale, true); changed = Text(scale, true); rest = Text(scale, true); after = Text(scale, true);
        field.Height = 40 * scale; caret.Height = 18 * scale;
        timer = DispatcherQueue.CreateTimer(); timer.IsRepeating = false; timer.Tick += (_, _) => Tick();
        var line = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
        line.Children.Add(done); line.Children.Add(before); line.Children.Add(changed); line.Children.Add(rest); line.Children.Add(caret); line.Children.Add(after);
        field.Child = line;
        mode.Child = modeText;
        floating.Children.Add(surface); floating.Children.Add(mode);
        stage.Children.Add(field); stage.Children.Add(floating);
        keycap.Child = keyText;
        var bar = new Grid { Margin = new Thickness(0, 8, 0, 0), MinHeight = 24 };
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto }); bar.ColumnDefinitions.Add(new ColumnDefinition());
        bar.Children.Add(keycap); Grid.SetColumn(caption, 1); bar.Children.Add(caption);
        var layout = new Grid { Padding = new Thickness(12) };
        layout.RowDefinitions.Add(new RowDefinition()); layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto }); layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        layout.Children.Add(stage); Grid.SetRow(bar, 1); layout.Children.Add(bar); Grid.SetRow(keyboardArea, 2); layout.Children.Add(keyboardArea);
        Content = new Border { CornerRadius = new CornerRadius(12), BorderThickness = new Thickness(1), Child = layout, Background = Motion.Resource("SjFillControlBrush"), BorderBrush = Motion.Resource("SjStrokeBrush") };
        field.Background = Motion.Resource("SjFillSelectedBrush"); field.BorderBrush = Motion.Resource("SjStrokeBrush");
        keycap.Background = Motion.Resource("SjFillSelectedBrush"); keycap.BorderBrush = Motion.Resource("SjStrokeBrush");
        keyText.Foreground = Motion.Resource("SjText1Brush"); caption.Foreground = Motion.Resource("SjText2Brush");
        done.Foreground = before.Foreground = rest.Foreground = after.Foreground = Motion.Resource("SjText1Brush"); changed.Foreground = Motion.Resource("SjAccentTextBrush"); caret.Fill = Motion.Accent;
        AutomationProperties.SetAccessibilityView(stage, AccessibilityView.Raw);
        AutomationProperties.SetAccessibilityView(bar, AccessibilityView.Raw);
        stage.SizeChanged += (_, _) => Place();
        ActualThemeChanged += (_, _) => Render();
        Loaded += (_, _) => Start();
        Unloaded += (_, _) => timer.Stop();
    }
    static TextBlock Text(double scale, bool underline = false) => new() { FontSize = 15 * scale, VerticalAlignment = VerticalAlignment.Center, TextDecorations = underline ? Windows.UI.Text.TextDecorations.Underline : Windows.UI.Text.TextDecorations.None };

    internal void Play(DemoScript next)
    {
        bool replacing = script is not null && script != next;
        script = next;
        if (face != next.Keys)
        {
            face = next.Keys;
            keyboardArea.Child = keyboard = face is { } keys ? new MiniKeyboard(keys) : null;
            keyboardArea.Visibility = keyboard is null ? Visibility.Collapsed : Visibility.Visible;
        }
        AutomationProperties.SetName(this, "示範動畫：" + next.Frames[next.Keyframe].Caption);
        Start();
        // Another choice: the scene settles in again rather than cutting.
        if (replacing && IsLoaded && Animated) Settle(stage, 10, Motion.Slow);
    }
    internal void Stop() => timer.Stop();
    void Start()
    {
        if (script is null || !IsLoaded) return;
        timer.Stop();
        index = Animated ? 0 : script.Keyframe;
        shownKey = ""; previous = null;
        Blink();
        Render();
        if (Animated) { timer.Interval = TimeSpan.FromMilliseconds(script.Frames[index].Ms); timer.Start(); }
    }
    void Tick()
    {
        if (script is null) return;
        // Turned off while running: settle on the key frame.
        if (!Animated) { Start(); return; }
        index = (index + 1) % script.Frames.Count;
        Render();
        timer.Interval = TimeSpan.FromMilliseconds(script.Frames[index].Ms);
        timer.Start();
    }
    internal int FrameForVerification => index;
    internal bool RunningForVerification => timer.IsRunning;
    internal string CaptionForVerification => caption.Text;
    internal void RestartForVerification() => Start();

    static SolidColorBrush Brush(Color color) => new(color);

    void Render()
    {
        if (script is null) return;
        var frame = script.Frames[index];
        // A trailing space has no width in a TextBlock.
        static string Shown(string text) => text.Replace(' ', ' ');
        int split = frame.Caret < 0 ? frame.Composing.Length : frame.Caret;
        done.Text = Shown(frame.Done);
        // The part the core just rewrote stands out from what it left alone.
        int from = frame.ChangedLength > 0 ? frame.ChangedStart : split, to = from + frame.ChangedLength;
        before.Text = Shown(frame.Composing[..from]); changed.Text = Shown(frame.Composing[from..to]); rest.Text = Shown(frame.Composing[to..split]);
        after.Text = Shown(frame.Composing[split..]);
        caption.Text = frame.Caption;
        keyText.Text = frame.Key;
        keycap.Visibility = frame.Key.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        caption.Margin = new Thickness(frame.Key.Length == 0 ? 0 : 8, 0, 0, 0);
        if (frame.Key.Length > 0) Press();
        keyboard?.Light(frame.Pressed);
        shownKey = frame.Key;
        var palette = CandidateLook.Of(ActualTheme);
        surface.Background = Brush(palette.Background); surface.BorderBrush = Brush(palette.Border);
        mode.Background = Brush(palette.Background); mode.BorderBrush = Brush(palette.Border); modeText.Foreground = Brush(palette.Text);
        var content = new StackPanel();
        if (frame.Panel is { } panel) content.Children.Add(PanelRow(frame, panel, palette.Label, palette.Mark));
        if (frame.Panel is not null && frame.List is not null) content.Children.Add(new Border { Height = 1, Margin = new Thickness(9, 1, 9, 1), Background = Brush(palette.Divider) });
        if (frame.List is { } list) content.Children.Add(palette.List(list, WordSize, ItemHeight));
        surface.Child = content;
        surface.CornerRadius = new CornerRadius(14);
        surface.Visibility = frame.List is null && frame.Panel is null ? Visibility.Collapsed : Visibility.Visible;
        modeText.Text = frame.Mode ?? "";
        mode.Visibility = frame.Mode is null ? Visibility.Collapsed : Visibility.Visible;
        Place();
        Animate(previous, frame, content);
        previous = frame;
    }
    /// What changed since the last frame decides the movement; the first frame of a loop just appears.
    void Animate(DemoFrame? last, DemoFrame frame, StackPanel content)
    {
        if (!Animated || last is null) return;
        bool open = frame.List is not null || frame.Panel is not null, wasOpen = last.List is not null || last.Panel is not null;
        if (open && !wasOpen) Open();
        else if (open && frame.List is { } list && last.List is { } before)
        {
            if (list.Items.SequenceEqual(before.Items) && list.Layout == before.Layout && list.Selected != before.Selected)
                Glide(content, list.Selected, before.Selected);
            else if (!list.Items.SequenceEqual(before.Items) || list.Layout != before.Layout) Settle(surface, 6, Motion.Normal);
        }
        if (frame.Mode is not null && frame.Mode != last.Mode) Pop(mode);
        if (frame.ChangedLength > 0) Settle(changed, -6, Motion.Slow);
        // A commit: the text drops into the field.
        if (frame.Done.Length > last.Done.Length) Settle(done, -5, Motion.Normal);
    }
    /// Fades in and grows from the caret side over Fast, as `candidate.rs` opens the real window.
    void Open()
    {
        var v = ElementCompositionPreview.GetElementVisual(surface); var c = v.Compositor;
        v.CenterPoint = new Vector3(8, 0, 0);
        var grow = c.CreateVector3KeyFrameAnimation(); grow.InsertKeyFrame(0, new Vector3(0.92f, 0.92f, 1)); grow.InsertKeyFrame(1, Vector3.One, Motion.Ease(c, Motion.Smooth)); grow.Duration = Motion.Duration(Motion.Normal);
        var fade = c.CreateScalarKeyFrameAnimation(); fade.InsertKeyFrame(0, 0); fade.InsertKeyFrame(1, 1, Motion.Ease(c, Motion.Smooth)); fade.Duration = Motion.Duration(Motion.Fast);
        v.StartAnimation("Scale", grow); v.StartAnimation("Opacity", fade);
    }
    /// The selected pill slides from the previous item to the new one.
    static void Glide(StackPanel content, int selected, int before)
    {
        if (content.Children[^1] is not StackPanel rows || selected >= rows.Children.Count) return;
        var pill = rows.Children[selected];
        bool across = rows.Orientation == Orientation.Horizontal;
        // Where item i starts; Place has just measured them.
        double Start(int i) => rows.Children.Take(i).Sum(item => (across ? item.DesiredSize.Width : ItemHeight) + rows.Spacing);
        float from = (float)(Start(before) - Start(selected));
        ElementCompositionPreview.SetIsTranslationEnabled(pill, true);
        var v = ElementCompositionPreview.GetElementVisual(pill); var c = v.Compositor;
        var move = c.CreateVector3KeyFrameAnimation();
        move.InsertKeyFrame(0, across ? new Vector3(from, 0, 0) : new Vector3(0, from, 0)); move.InsertKeyFrame(1, Vector3.Zero, Motion.Ease(c, Motion.Glide));
        move.Duration = Motion.Duration(Motion.Normal);
        v.StartAnimation("Translation", move);
    }
    static void Settle(UIElement element, float rise, double ms)
    {
        ElementCompositionPreview.SetIsTranslationEnabled(element, true);
        var v = ElementCompositionPreview.GetElementVisual(element); var c = v.Compositor;
        var move = c.CreateVector3KeyFrameAnimation(); move.InsertKeyFrame(0, new Vector3(0, rise, 0)); move.InsertKeyFrame(1, Vector3.Zero, Motion.Ease(c, Motion.Smooth)); move.Duration = Motion.Duration(ms);
        var fade = c.CreateScalarKeyFrameAnimation(); fade.InsertKeyFrame(0, 0.2f); fade.InsertKeyFrame(1, 1, Motion.Ease(c, Motion.Smooth)); fade.Duration = Motion.Duration(ms);
        v.StartAnimation("Translation", move); v.StartAnimation("Opacity", fade);
    }
    static void Pop(FrameworkElement element)
    {
        var v = ElementCompositionPreview.GetElementVisual(element); var c = v.Compositor;
        v.CenterPoint = new Vector3((float)element.Width / 2, (float)element.Height / 2, 0);
        var grow = c.CreateVector3KeyFrameAnimation(); grow.InsertKeyFrame(0, new Vector3(0.6f, 0.6f, 1)); grow.InsertKeyFrame(1, Vector3.One, Motion.Ease(c, Motion.Spring)); grow.Duration = Motion.Duration(Motion.Slow);
        var fade = c.CreateScalarKeyFrameAnimation(); fade.InsertKeyFrame(0, 0); fade.InsertKeyFrame(1, 1); fade.Duration = Motion.Duration(Motion.Fast);
        v.StartAnimation("Scale", grow); v.StartAnimation("Opacity", fade);
    }
    /// The whole sentence with the marked part on a faint accent pill, as `candidate.rs` draws it.
    static UIElement PanelRow(DemoFrame frame, string text, Color label, Color mark)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(6, 2, 6, 2) };
        TextBlock Run(string part) => new() { Text = part, FontSize = WordSize, Foreground = Brush(label), VerticalAlignment = VerticalAlignment.Center };
        if (frame.MarkStart < 0 || frame.MarkLength == 0) { row.Children.Add(Run(text)); return row; }
        row.Children.Add(Run(text[..frame.MarkStart]));
        row.Children.Add(new Border { Background = Brush(mark), CornerRadius = new CornerRadius(6), Padding = new Thickness(3, 0, 3, 0), Margin = new Thickness(-3, 0, -3, 0), Child = Run(text.Substring(frame.MarkStart, frame.MarkLength)) });
        row.Children.Add(Run(text[(frame.MarkStart + frame.MarkLength)..]));
        return row;
    }
    /// Below the caret and inside the scene, as the real window keeps to the work area.
    void Place()
    {
        var unbounded = new Windows.Foundation.Size(double.PositiveInfinity, double.PositiveInfinity);
        surface.Measure(unbounded);
        double x = field.Padding.Left;
        foreach (var part in new[] { done, before, changed, rest }) { part.Measure(unbounded); x += part.DesiredSize.Width; }
        double top = field.Height + 6;
        Canvas.SetLeft(surface, Math.Max(0, Math.Min(x - 8, stage.ActualWidth - surface.DesiredSize.Width)));
        Canvas.SetTop(surface, top);
        Canvas.SetLeft(mode, Math.Max(0, Math.Min(x + 2, stage.ActualWidth - mode.Width)));
        Canvas.SetTop(mode, top);
    }
    void Press()
    {
        if (!Animated) return;
        var visual = ElementCompositionPreview.GetElementVisual(keycap);
        var c = visual.Compositor;
        visual.CenterPoint = new Vector3((float)keycap.ActualWidth / 2, (float)keycap.ActualHeight / 2, 0);
        var press = c.CreateVector3KeyFrameAnimation();
        press.InsertKeyFrame(0.35f, new Vector3(0.86f, 0.86f, 1), Motion.Ease(c, Motion.Smooth));
        press.InsertKeyFrame(1, Vector3.One, Motion.Ease(c, Motion.Spring));
        press.Duration = Motion.Duration(Motion.Normal);
        visual.StartAnimation("Scale", press);
    }
    void Blink()
    {
        var visual = ElementCompositionPreview.GetElementVisual(caret);
        var c = visual.Compositor;
        if (!Animated) { visual.StopAnimation("Opacity"); visual.Opacity = 1; return; }
        var blink = c.CreateScalarKeyFrameAnimation();
        blink.InsertKeyFrame(0, 1); blink.InsertKeyFrame(0.5f, 1); blink.InsertKeyFrame(0.51f, 0); blink.InsertKeyFrame(1, 0);
        blink.Duration = TimeSpan.FromMilliseconds(1060); blink.IterationBehavior = AnimationIterationBehavior.Forever;
        visual.StartAnimation("Opacity", blink);
    }
}
