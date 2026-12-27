using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// Opt-in harness for the bar beside selected text (GTK #768, #868, #870). It
/// invokes the buttons through UI Automation, so it injects no input and never
/// takes the focus from another window. It does not press Copy, which would
/// replace the clipboard. Set VITELA_SMOKE_OUTPUT to an existing directory for
/// its log.
/// </summary>
public partial class App : Application
{
    private MainWindow? _window;
    public App() => BundledPdfium.PointCoreAtBundledLibrary();
    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var output = Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")
            ?? throw new InvalidOperationException("Set VITELA_SMOKE_OUTPUT to an existing directory.");
        var log = Path.Combine(output, "selection-bar-smoke.log");
        File.WriteAllText(log, "");
        UnhandledException += (_, error) => File.AppendAllText(log, "\nUNHANDLED " + error.Exception);
        _window = new MainWindow();
        _window.AppWindow.Show(activateWindow: false);
        try
        {
            await _window.SelectionBarSmokeAsync();
            File.AppendAllText(log, "PASS the bar shows beside a finished selection, inside the page view, follows scrolling and zoom, and hides while a tool is armed, when dismissed and for a click; Highlight marks the lines and hides it; Find in document searches for the selected words, across lines too; Edit text opens the editor; a document that refuses annotations greys the marks out.");
        }
        catch (Exception error) { File.AppendAllText(log, "FAIL " + error); }
        finally { _window.CloseAfterSelectionBarSmoke(); }
    }
}

public sealed partial class MainWindow
{
    internal void CloseAfterSelectionBarSmoke()
    {
        _approvedClose = true;
        if (!_windowClosed) Close();
    }

    internal async Task SelectionBarSmokeAsync()
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        async Task Wait(Func<bool> predicate, string message)
        {
            for (var i = 0; i < 200 && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), message);
        }
        bool Shown() => SelectionActionsBar.Visibility == Visibility.Visible;
        Button Bar(string label) => SelectionActionsButtons.Children.OfType<Button>().Single(button => Equals(button.Content, label));
        void Press(string label) => ((IInvokeProvider)new ButtonAutomationPeer(Bar(label)).GetPattern(PatternInterface.Invoke)).Invoke();
        // Opens More and chooses the entry.
        async Task More(string label)
        {
            var menu = (MenuFlyout)Bar("⋯").Flyout;
            menu.ShowAt(Bar("⋯"));
            await Wait(() => menu.IsOpen, "More did not open");
            var item = menu.Items.OfType<MenuFlyoutItem>().Single(entry => entry.Text == label);
            Check(item.IsEnabled, label + " is disabled");
            new MenuFlyoutItemAutomationPeer(item).Invoke();
            menu.Hide();
            await Wait(() => !menu.IsOpen, "More did not close");
            await Task.Delay(300);
        }

        await Wait(() => _shellInitialized && Content.XamlRoot is not null, "Shell not loaded");
        await OpenDocumentAsync(SampleDisplayName, await File.ReadAllBytesAsync(SamplePath));
        await Wait(() => _slots.Count > 0 && _annotationState?.EditingAllowed == true && ContentEditButton.IsEnabled, "The sample did not open for editing");
        await EnsurePageCharactersAsync(0);
        var run = (await _facade.PageTextEditTargetsAsync(_session!.SessionId, 0)).Value!.Where(text => text.Text.Trim().Length > 4).MaxBy(text => text.Bounds.Y)!;
        var line = run.Bounds;
        async Task Select()
        {
            // What a drag leaves when the button comes up.
            _textSelection = new TextDrag(0, new(line.X, line.Y + line.Height / 2), new(line.X + line.Width, line.Y + line.Height / 2));
            RedrawSelection();
            OfferSelectionBar();
            await Wait(Shown, "The bar did not show beside the selection");
        }
        (double X, double Y) At() => (Canvas.GetLeft(SelectionActionsBar), Canvas.GetTop(SelectionActionsBar));

        await Select();
        SelectionActionsBar.UpdateLayout();
        var at = At();
        Check(at.X >= 0 && at.Y >= 0 && at.X + SelectionActionsBar.ActualWidth <= QuickActionsLayer.ActualWidth + 1
            && at.Y + SelectionActionsBar.ActualHeight <= QuickActionsLayer.ActualHeight + 1, $"The bar is outside the page view at {at}");
        Check(AutomationProperties.GetName(SelectionActionsBar) == "Selected text actions", "The bar has no accessible name");
        PageScroller.ChangeView(null, PageScroller.VerticalOffset + 30, null, disableAnimation: true);
        await Wait(() => Math.Abs(At().Y - (at.Y - 30)) <= 1.5, $"The bar did not follow a 30 px scroll from {at}: {At()}");
        PageScroller.ChangeView(null, PageScroller.ScrollableHeight, null, disableAnimation: true);
        await Wait(() => !Shown(), "The bar stays when its text is scrolled away");
        PageScroller.ChangeView(null, 0, null, disableAnimation: true);
        await Wait(Shown, "The bar did not come back with its text");

        var home = At();
        ApplyZoom(ZoomPresets.All.Single(preset => ZoomPresets.Label(preset) == "200%").Zoom);
        await Wait(() => Shown() && Math.Abs(At().Y - home.Y) > 20, $"The bar did not follow the zoom from {home}: {At()}");
        Arm(AnnotationKind.Ink);
        await Wait(() => !Shown(), "An armed tool keeps the bar");
        Arm(null);
        await Wait(Shown, "Disarming did not bring the bar back");
        Check(DismissSelectionBar() && !Shown() && SelectedTextPage() == 0, "Dismissing the bar must keep the text selected");
        UpdateViewport(intermediate: false);
        await Task.Delay(100);
        Check(!Shown() && !DismissSelectionBar(), "A dismissed bar came back");

        await Select();
        _textSelection = new TextDrag(0, new(line.X, line.Y), new(line.X, line.Y));
        RedrawSelection();
        OfferSelectionBar();
        await Wait(() => !Shown(), "A click that selects nothing leaves the bar up");
        await Select();
        var state = _annotationState!;
        _annotationState = state with { EditingAllowed = false };
        RefreshSelectionBar();
        Check(Shown() && !Bar("Highlight").IsEnabled && !Bar("Note").IsEnabled && Bar("Copy").IsEnabled, "A document that refuses annotations does not grey the marks out");
        _annotationState = state;
        RefreshSelectionBar();

        var lines = SelectedTextLines();
        Press("Highlight");
        await Wait(() => !_isBusy && _annotationState!.Annotations.Count == lines.Count, "Highlight did not mark the lines");
        Check(!Shown() && _annotationState!.Annotations.All(mark => mark.Kind == AnnotationKind.Highlight), "Highlight left the bar up or made another mark");

        await Select();
        _textSelection = _textSelection!.Value with { Focus = new(line.X + line.Width, line.Y - line.Height * 3) };
        Check(SelectedTextLines().Count > 1, "The selection does not span lines");
        await More("Find in document");
        await Wait(() => !_searchPending && SearchResultsList.Items.Count > 0, "Find found nothing across lines: " + SearchStatus.Text);
        _documentFindFlyout.Hide();
        await Select();
        var words = SelectionBar.Query(SelectedText()!);
        await More("Find in document");
        await Wait(() => !_searchPending && SearchResultsList.Items.Count > 0, $"Find found nothing for '{words}': {SearchStatus.Text}");
        Check(SearchBox.Text == words && !Shown(), $"Find looked for '{SearchBox.Text}'");
        _documentFindFlyout.Hide();

        await Select();
        await More("Edit text");
        await Wait(() => _pump.Box is not null, "Edit text opened no editor: " + AnnotationStatus.Text);
        Check(_contentEditMode && !Shown(), "Edit content keeps the reading bar");
        SetContentEditMode(false);
        await Wait(() => _pump.Box is null, "The editor did not close");
    }
}
