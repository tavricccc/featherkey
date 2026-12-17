using System.Numerics;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
using Microsoft.UI.Xaml.Input;
using Shanjie_UI.Controls;
using Shanjie_UI.Setup;
using Windows.System;
namespace Shanjie_UI;

/// <summary>
/// The initial setup, one thing per screen, in chapters the title bar lists: an introduction, the choices that matter
/// and a finish. The short way asks only the most common ones. It edits its own <see cref="QuickSetupDraft"/>, not the
/// settings page's draft, and saves only on the way to the finish; the try boxes borrow the file until then
/// (<see cref="SetupTrial"/>). Screens slide in from the side they come from; with Windows animations off they appear.
/// </summary>
public sealed partial class QuickSetupView : UserControl
{
    const string WelcomeKey = "welcome", FinishKey = "finish";
    /// <param name="Chapter">Null for the welcome, which comes before the chapters.</param>
    sealed record Step(string Key, SetupChapter? Chapter, Func<Page> Build);
    readonly QuickSetupDraft draft = new();
    readonly SetupQuestions questions;
    List<SetupQuestion> asked = [];
    List<Step> steps = [];
    readonly Action<bool> finished;
    readonly Action minimize, close;
    readonly bool reopened;
    int step = -1;
    bool full = true, applied, leaving;
    Page? page;
    Choreography? motion;

    internal QuickSetupView(bool reopened, Action<bool> finished, Action minimize, Action close)
    {
        this.reopened = reopened; this.finished = finished; this.minimize = minimize; this.close = close;
        questions = new(draft);
        InitializeComponent();
        SkipButton.Content = reopened ? "取消" : draft.HadSettings ? "略過，保留現在的設定" : "略過，先用預設值";
        AutomationProperties.SetLiveSetting(StepText, AutomationLiveSetting.Polite);
        Rail.Chosen += chapter => Go(steps.FindIndex(s => s.Chapter == Chapters[chapter]));
        Rail.SizeChanged += (_, _) => CaptionChanged?.Invoke();
        BuildSteps();
        Loaded += (_, _) => { if (step < 0) Show(0); };
        // After the window has settled into the theme, which sets the brushes the screens take.
        ActualThemeChanged += (_, _) => DispatcherQueue.TryEnqueue(Repaint);
    }
    internal FrameworkElement Caption => CaptionArea;
    /// The chapters take clicks in the title bar, so the window asks again when they change.
    internal event Action? CaptionChanged;
    /// An answer changed the look: the window shows it until the flow is left.
    internal event Action<Models.ProfileDocument>? Previewing;
    List<SetupChapter> Chapters => steps.Where(s => s.Chapter is not null).Select(s => s.Chapter!.Value).Distinct().ToList();
    bool Finishing => step == steps.Count - 1;

    /// Answers only change what comes after them, so the screen on show keeps its place.
    void BuildSteps()
    {
        asked = [.. questions.All().Where(q => full || q.Quick)];
        steps = [new(WelcomeKey, null, Welcome), .. full ? Introduction() : [], .. asked.Select(q => new Step(q.Key, q.Chapter, () => Ask(q))), new(FinishKey, SetupChapter.Finish, Finish)];
        Rail.SetChapters([.. Chapters.Select(SetupQuestions.ChapterName)], (Style)Root.Resources["QuietButton"]);
    }

    internal QuickSetupDraft DraftForVerification => draft;
    internal string StepForVerification => steps[step].Key;
    internal IReadOnlyList<string> StepsForVerification => [.. steps.Select(s => s.Key)];
    internal int ChaptersForVerification => Rail.CountForVerification;
    internal TypingDemo? DemoForVerification => page?.Demo;
    internal bool PreviewShownForVerification => page?.Preview is not null;
    internal bool SkipOfferedForVerification => SkipButton.Visibility == Visibility.Visible;
    internal string SkipTextForVerification => (string)SkipButton.Content;
    internal bool CustomizeOfferedForVerification => CustomizeButton.Visibility == Visibility.Visible;
    internal string CustomizeTextForVerification => (string)CustomizeButton.Content;
    internal string NextTextForVerification => (string)NextButton.Content;
    internal string TitleForVerification => page?.Title ?? "";
    internal void ShortWayForVerification(bool quick) { full = !quick; BuildSteps(); }
    /// Goes straight to a screen, as if the person had walked there.
    internal void ActivateForVerification(string key) => Go(steps.FindIndex(s => s.Key == key));
    internal SetupQuestion QuestionForVerification(string key) => asked.First(q => q.Key == key);
    internal void SelectForVerification(string key, int index) => Answer(QuestionForVerification(key), index);
    internal void ChooseForVerification(QuickTemplate template) => SelectForVerification("template", template switch { QuickTemplate.Shanjie => 0, QuickTemplate.Windows => 1, _ => 2 });
    internal void TryForVerification() => Guard(draft.Try);
    internal void CustomizeForVerification() => Customize(this, new RoutedEventArgs());
    internal void NextForVerification() => Next(this, new RoutedEventArgs());
    internal void BackForVerification() => Back(this, new RoutedEventArgs());
    internal void SkipForVerification() => Skip(this, new RoutedEventArgs());
    internal void KeyForVerification(VirtualKey key) => Handle(key, null);

    void MinimizeWindow(object sender, RoutedEventArgs args) => minimize();
    void CloseWindow(object sender, RoutedEventArgs args) => close();
    void Skip(object sender, RoutedEventArgs args) => Leave();
    void Customize(object sender, RoutedEventArgs args) => Go(1);
    void Back(object sender, RoutedEventArgs args) { if (step > 0) Go(step - 1); }
    void Next(object sender, RoutedEventArgs args) { if (step == 0) UseDefaults(); else if (Finishing) Leave(); else Go(step + 1); }
    /// One-click express setup: apply the default template and finish right away.
    void UseDefaults()
    {
        if (leaving) return;
        draft.Choose(QuickTemplate.Windows);
        if (Apply()) Leave();
    }
    /// The finish is only reached by saving; everywhere else is a plain step.
    void Go(int next)
    {
        if (leaving || next < 0 || next == step || (next == steps.Count - 1 && !Apply())) return;
        Show(next);
    }
    /// Enter goes on, Esc goes back; inside the try box both belong to the text.
    void RootKeyDown(object sender, KeyRoutedEventArgs args) { if (!args.Handled) args.Handled = Handle(args.Key, args.OriginalSource); }
    bool Handle(VirtualKey key, object? source)
    {
        if (source is TextBox || (key == VirtualKey.Enter && source is Button)) return false;
        if (key == VirtualKey.Enter) { Next(this, new RoutedEventArgs()); return true; }
        if (key == VirtualKey.Escape && step > 0) { Back(this, new RoutedEventArgs()); return true; }
        return false;
    }
    /// Skipping, closing the flow and starting to type all hand back to the settings: the flow fades and settles away.
    void Leave()
    {
        if (leaving || !Abandon()) return;
        leaving = true;
        var t = new Choreography(ElementCompositionPreview.GetElementVisual(Root).Compositor, 280);
        var v = Choreography.Of(Root);
        v.CenterPoint = new Vector3((float)Root.ActualWidth / 2, (float)Root.ActualHeight / 2, 0);
        t.Scalar(v, "Opacity", 1, 0, 0, 260, Motion.Exit);
        t.Vector3(v, "Scale", Vector3.One, new Vector3(0.985f, 0.985f, 1), 0, 280, Motion.Exit);
        motion = t;
        t.Then(() => finished(applied));
    }
    /// Whatever was only tried goes back to what is saved. Also runs when the window closes.
    internal bool Abandon() => Guard(draft.Abandon);
    bool Apply() => Guard(() => applied = draft.Apply());
    bool Guard(Action write)
    {
        try { write(); ErrorText.Visibility = Visibility.Collapsed; return true; }
        catch (Exception error) when (error is InvalidDataException or InvalidOperationException or IOException or UnauthorizedAccessException)
        {
            ErrorText.Text = "無法儲存設定：" + error.Message; ErrorText.Visibility = Visibility.Visible; return false;
        }
    }

    /// The screens are built in code with the brushes of one theme, so another theme makes the one on show again, in place.
    void Repaint()
    {
        if (page is not { } old || leaving) return;
        bool typing = FocusManager.GetFocusedElement(XamlRoot) is TextBox;
        old.Demo?.Stop();
        page = steps[step].Build();
        Pages.Children.Clear(); Pages.Children.Add(page.Root);
        AutomationProperties.SetName(page.Root, page.Title);
        if (page.Mark is { } mark) { var t = new Choreography(ElementCompositionPreview.GetElementVisual(Pages).Compositor, 2100); mark.Play(t, 0); t.Then(() => { }); }
        Progress();
        if (!typing && page.Focus is { } focus) { var shown = page; shown.Root.Loaded += (_, _) => { if (page == shown) focus.Focus(FocusState.Programmatic); }; }
    }

    void Show(int next)
    {
        int previous = step; step = next;
        int direction = previous < 0 || next >= previous ? 1 : -1;
        var old = page;
        page = steps[next].Build();
        // An unfinished earlier change may have left more than one page behind.
        foreach (var stale in Pages.Children.Where(child => child != old?.Root).ToList()) Pages.Children.Remove(stale);
        Pages.Children.Add(page.Root);
        old?.Demo?.Stop();
        if (old is not null) old.Root.IsHitTestVisible = false;
        AutomationProperties.SetName(page.Root, page.Title);

        bool finish = Finishing;
        var t = new Choreography(ElementCompositionPreview.GetElementVisual(Pages).Compositor, finish ? 2100 : 700);
        if (old is not null) t.Leave(old.Root, new Vector3(-48 * direction, 0, 0), 0, 240);
        double start = old is null ? 60 : 80;
        if (finish) page.Mark!.Play(t, start);
        if (page.Hero is { } hero)
        {
            var v = Choreography.Of(hero, false);
            v.CenterPoint = new Vector3((float)hero.Width / 2, (float)hero.Height / 2, 0);
            t.Vector3(v, "Scale", new Vector3(0.72f, 0.72f, 1), Vector3.One, start, 720, Motion.Spring);
        }
        for (int i = 0; i < page.Parts.Count; i++)
        {
            // Questions drift in from the side they come from; the welcome and the finish rise.
            var offset = finish || next == 0 ? new Vector3(0, 18, 0) : new Vector3(44 * direction, 0, 0);
            t.Enter(page.Parts[i], offset, (finish ? start + 880 : start) + i * 40, 480);
        }
        Progress(previous < 0 ? null : t);
        motion = t;
        t.Then(() => { if (old is not null && page != old) Pages.Children.Remove(old.Root); });
        ErrorText.Visibility = Visibility.Collapsed;
        // Screens with nothing to choose leave the keyboard on the way forward, not on skipping.
        if (page.Focus is { } focus) { var shown = page; shown.Root.Loaded += (_, _) => { if (page == shown) focus.Focus(FocusState.Programmatic); }; }
        else NextButton.Focus(FocusState.Programmatic);
        if (step != previous && AutomationPeer.ListenerExists(AutomationEvents.LiveRegionChanged))
            FrameworkElementAutomationPeer.FromElement(StepText)?.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
    }
    /// The chapters and the buttons for the screen on show; an answer can add or drop later screens.
    void Progress(Choreography? t = null)
    {
        if (step < 0) return;
        bool welcome = step == 0;
        Rail.Visibility = welcome ? Visibility.Collapsed : Visibility.Visible;
        if (steps[step].Chapter is { } chapter)
        {
            int first = steps.FindIndex(s => s.Chapter == chapter), count = steps.Count(s => s.Chapter == chapter);
            Rail.Set(Chapters.IndexOf(chapter), (step - first + 1.0) / count, t);
        }
        StepText.Text = welcome ? "" : $"第 {step} 步，共 {steps.Count - 1} 步";
        CustomizeButton.Visibility = welcome ? Visibility.Visible : Visibility.Collapsed;
        BackButton.Visibility = welcome ? Visibility.Collapsed : Visibility.Visible;
        // Once the choices are saved, skipping would no longer keep the earlier settings, so it stops being offered.
        // On a fresh install welcome screen, "使用預設設定" already applies defaults, so a redundant skip button is hidden.
        SkipButton.Visibility = Finishing || applied || (welcome && !reopened && !draft.HadSettings) ? Visibility.Collapsed : Visibility.Visible;
        NextButton.Content = welcome ? "使用預設設定" : Finishing ? "開始使用" : step == steps.Count - 2 ? "套用" : "繼續";
    }
}
