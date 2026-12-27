using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;
using Path = System.IO.Path;

namespace Pdf.Windows;

/// <summary>
/// Opt-in harness for the page menu's selected-text entries (GTK #766, #862,
/// #864). It opens the real menu and invokes its entries through UI
/// Automation, so it injects no input and never takes the focus from another
/// window. Set VITELA_SMOKE_OUTPUT to an existing directory for its log.
/// </summary>
public partial class App : Application
{
    private MainWindow? _window;
    public App() => BundledPdfium.PointCoreAtBundledLibrary();
    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var output = Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")
            ?? throw new InvalidOperationException("Set VITELA_SMOKE_OUTPUT to an existing directory.");
        var log = Path.Combine(output, "selected-text-menu-smoke.log");
        File.WriteAllText(log, "");
        UnhandledException += (_, error) => File.AppendAllText(log, "\nUNHANDLED " + error.Exception);
        _window = new MainWindow();
        _window.AppWindow.Show(activateWindow: false);
        try
        {
            await _window.SelectedTextMenuSmokeAsync();
            File.AppendAllText(log, "PASS the page menu marks each selected line, one undo step per line, and an underline is a thin rule under it; Add note leaves a note at the end of the selection; Edit text opens the editor there; no selection, another page or a mode offers none of them, and a read-only document greys the marks out.");
        }
        catch (Exception error) { File.AppendAllText(log, "FAIL " + error); }
        finally { _window.CloseAfterSelectedTextMenuSmoke(); }
    }
}

public sealed partial class MainWindow
{
    internal void CloseAfterSelectedTextMenuSmoke()
    {
        _approvedClose = true;
        if (!_windowClosed) Close();
    }

    internal async Task SelectedTextMenuSmokeAsync()
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        async Task Wait(Func<bool> predicate, string message)
        {
            for (var i = 0; i < 200 && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), message);
        }
        static IEnumerable<DependencyObject> Descendants(DependencyObject parent)
        {
            yield return parent;
            for (var i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
                foreach (var child in Descendants(VisualTreeHelper.GetChild(parent, i))) yield return child;
        }
        MenuFlyoutItem? Entry(string label) => _contextMenu?.Items.OfType<MenuFlyoutItem>().SingleOrDefault(item => item.Text == label);
        async Task Open(int page)
        {
            ShowContextMenu(new ContextMenuRequest(_slots[page].Annotations, new(20, 20), PageMenuSections(page)));
            await Wait(() => _contextMenu?.IsOpen == true, "The menu did not open");
        }
        async Task Close()
        {
            _contextMenu?.Hide();
            await Wait(() => _contextMenu is null, "The menu did not close");
        }
        async Task Choose(string label)
        {
            await Open(0);
            Check(Entry(label) is { IsEnabled: true }, label + " is missing or disabled");
            new MenuFlyoutItemAutomationPeer(Entry(label)!).Invoke();
            await Close();
        }

        await Wait(() => _shellInitialized && Content.XamlRoot is not null, "Shell not loaded");
        await OpenDocumentAsync(SampleDisplayName, await File.ReadAllBytesAsync(SamplePath));
        await Wait(() => _slots.Count > 1 && _annotationState?.EditingAllowed == true && ContentEditButton.IsEnabled, "The sample did not open for editing");
        await EnsurePageCharactersAsync(0);
        // The first two lines of text, dragged from the end of the second one back to the start.
        var runs = (await _facade.PageTextEditTargetsAsync(_session!.SessionId, 0)).Value!.Where(run => run.Text.Trim().Length > 2).ToList();
        var top = runs.MaxBy(run => run.Bounds.Y)!.Bounds;
        var next = runs.Where(run => run.Bounds.Y + run.Bounds.Height < top.Y).MaxBy(run => run.Bounds.Y)!.Bounds;
        void Select()
        {
            _textSelection = new TextDrag(0, new(next.X + next.Width, next.Y + next.Height / 2), new(top.X, top.Y + top.Height / 2));
            RedrawSelection();
        }

        await Open(0);
        Check(Entry("Highlight") is null && Entry("Copy") is { IsEnabled: false }, "Marks are offered with nothing selected");
        await Close();

        Select();
        var lines = SelectedTextLines();
        Check(lines.Count >= 2 && lines[0].Y > lines[^1].Y, $"Expected two lines from the top, got {lines.Count}");
        await Open(1);
        Check(Entry("Highlight") is null, "Another page offers the marks");
        await Close();
        var state = _annotationState!;
        _annotationState = state with { EditingAllowed = false };
        await Open(0);
        Check(Entry("Highlight") is { IsEnabled: false } && Entry("Add note…") is { IsEnabled: false } && Entry("Edit text") is { IsEnabled: true }, "A document that refuses annotations does not grey them out");
        await Close();
        _annotationState = state;

        await Choose("Underline");
        await Wait(() => !_isBusy && _annotationState!.Annotations.Count == lines.Count, "Not one mark per line");
        Check(_annotationState!.Annotations.Select(mark => mark.Rect).SequenceEqual(lines), "The marks are not on the lines");
        Check(_annotationState.Annotations.All(mark => mark.Kind == AnnotationKind.Underline), "Another kind of mark");
        Check(_textSelection is null && _selectedAnnotationId == _annotationState.Annotations[^1].Id, "The selection did not become the last mark");
        Check(AnnotationStatus.Text.StartsWith("Underline applied"), "Status: " + AnnotationStatus.Text);
        var rules = _slots[0].Annotations.Children.OfType<Rectangle>().Where(shape => shape.Width > 20).ToList();
        Check(rules.Count == lines.Count && rules.All(rule => rule.Height < lines[0].Height * _slots[0].Scale / 2), "An underline is painted over its text");
        for (var left = lines.Count - 1; left >= 0; left--)
        {
            await ApplyHistoryAsync(undo: true);
            Check(_annotationState!.Annotations.Count == left, "An undo did not take one line's mark");
        }

        Select();
        await Choose("Add note…");
        ContentDialog? Dialog() => VisualTreeHelper.GetOpenPopupsForXamlRoot(Content.XamlRoot)
            .SelectMany(popup => Descendants(popup.Child)).OfType<ContentDialog>().FirstOrDefault();
        await Wait(() => Dialog() is not null && Descendants(Dialog()!).OfType<Button>().Any(button => button.Name == "PrimaryButton"), "The note dialog did not open");
        var dialog = Dialog()!;
        ((TextBox)dialog.Content).Text = "A note";
        await Wait(() => dialog.IsPrimaryButtonEnabled, "The note cannot be added");
        var add = Descendants(dialog).OfType<Button>().Single(button => button.Name == "PrimaryButton");
        ((IInvokeProvider)new ButtonAutomationPeer(add).GetPattern(PatternInterface.Invoke)).Invoke();
        await Wait(() => !_dialogOpen && !_isBusy && _annotationState!.Annotations.Count == 1, "The note was not added");
        var note = _annotationState!.Annotations[0];
        Check(note.Kind == AnnotationKind.TextNote && note.Contents == "A note" && note.Rect == SelectedTextMarks.NoteAfter(lines[^1], _session!.Pages[0]), "The note is not at the end of the selection: " + note);

        Select();
        await Choose("Edit text");
        await Wait(() => _pump.Box is not null, "Edit text opened no editor: " + AnnotationStatus.Text);
        Check(_contentEditMode && SelectedTextPage() is null, "Edit text did not turn Edit content on");
        await Open(0);
        Check(Entry("Highlight") is null, "Edit content still offers the marks");
        await Close();
        SetContentEditMode(false);
        await Wait(() => _pump.Box is null, "The editor did not close");
        Check(_annotationState!.Annotations.Count == 1, "Opening the editor changed the annotations");
    }
}
