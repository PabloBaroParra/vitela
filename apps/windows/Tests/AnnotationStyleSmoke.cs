using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// Opt-in harness for the width, opacity and line style menus (GTK #821 to
/// #832). It invokes them through UI Automation, so it injects no input and
/// never takes the focus from another window. Set VITELA_SMOKE_OUTPUT to an
/// existing directory for its log.
/// </summary>
public partial class App : Application
{
    private MainWindow? _window;
    public App() => BundledPdfium.PointCoreAtBundledLibrary();
    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var output = Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")
            ?? throw new InvalidOperationException("Set VITELA_SMOKE_OUTPUT to an existing directory.");
        var log = System.IO.Path.Combine(output, "annotation-style-smoke.log");
        File.WriteAllText(log, "");
        UnhandledException += (_, error) => File.AppendAllText(log, "\nUNHANDLED " + error.Exception);
        _window = new MainWindow();
        _window.AppWindow.Show(activateWindow: false);
        try
        {
            await _window.AnnotationStyleSmokeAsync();
            File.AppendAllText(log, "PASS each menu changes the selected shape as one undo step, marks what it has and redraws it; the page draws the width, dash and opacity; text markup offers only opacity, a note none; an armed tool draws in the style chosen for it, each tool its own; a saved file keeps the style.");
        }
        catch (Exception error) { File.AppendAllText(log, "FAIL " + error); }
        finally { _window.CloseAfterAnnotationStyleSmoke(); }
    }
}

public sealed partial class MainWindow
{
    internal void CloseAfterAnnotationStyleSmoke()
    {
        _approvedClose = true;
        if (!_windowClosed) Close();
    }

    internal async Task AnnotationStyleSmokeAsync()
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        async Task Wait(Func<bool> predicate, string message)
        {
            for (var i = 0; i < 200 && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), message);
        }
        await Wait(() => _shellInitialized && Content.XamlRoot is not null, "Shell not loaded");
        await OpenDocumentAsync(SampleDisplayName, await File.ReadAllBytesAsync(SamplePath));
        await Wait(() => _slots.Count > 0 && _annotationState?.EditingAllowed == true && !_isBusy, "The sample did not open for editing");
        SelectToolPage("Annotate");

        async Task<Annotation> Add(PdfCoreAnnotationKind kind, double y, params PdfCorePoint[] points)
        {
            await ApplyEditAsync(new PdfCoreEdit.Add(kind, 0, new(40, y, 160, 40), new(200, 30, 30), points, "note"));
            _selectedAnnotationId = _annotationState!.Annotations.Last().Id;
            RedrawAnnotations();
            RestoreAnnotationControls();
            return Selected();
        }
        Annotation Selected() => _annotationState!.Annotations.Single(annotation => annotation.Id == _selectedAnnotationId);
        async Task Choose(DropDownButton button, string was, string label)
        {
            Check(button.IsEnabled, $"{button.Content} is disabled");
            var menu = (MenuFlyout)button.Flyout;
            menu.ShowAt(button);
            await Wait(() => menu.IsOpen, $"{button.Content} did not open");
            var items = menu.Items.OfType<RadioMenuFlyoutItem>().ToList();
            Check(items.Where(item => item.IsChecked).Select(item => item.Text).SequenceEqual([was]), $"{button.Content} does not mark {was}");
            var before = CurrentStyle;
            var chosen = items.Single(item => item.Text == label);
            new MenuFlyoutItemAutomationPeer(chosen).Invoke();
            await Wait(() => !_isBusy && CurrentStyle != before, $"{label} changed nothing");
            menu.Hide();
            await Task.Delay(300);
        }

        await Add(PdfCoreAnnotationKind.Shape, 600);
        await Choose(_strokeWidthButton, "1 pt", "4 pt");
        await Choose(_opacityButton, "100%", "50%");
        await Choose(_dashButton, "Solid", "Dashed");
        var style = new AnnotationStyle(50, new(4, DashPattern.Dashed));
        Check(Selected().Style == style, $"The menus left {Selected().Style}");
        var drawn = _slots[0].Annotations.Children.OfType<Rectangle>().Single(shape => shape.StrokeDashArray?.Count == 2);
        Check(Math.Abs(drawn.StrokeThickness - (4 * _slots[0].Scale + 1)) < 0.01 && ((SolidColorBrush)drawn.Stroke).Color.A == 110, "The page does not draw the style");
        await ApplyHistoryAndMetadataAsync(true);
        Check(_annotationState!.Annotations.Single().Style == style with { Stroke = new(4, DashPattern.Solid) }, "Undo did not take back one choice");
        await ApplyHistoryAndMetadataAsync(false);

        await Add(PdfCoreAnnotationKind.Ink, 0, new(260, 610), new(330, 640), new(420, 605));
        await Choose(_dashButton, "Solid", "Dotted");
        await Choose(_strokeWidthButton, "1 pt", "6 pt");
        await Add(PdfCoreAnnotationKind.Highlight, 540);
        Check(!_strokeWidthButton.IsEnabled && !_dashButton.IsEnabled, "Text markup offers a line");
        await Choose(_opacityButton, "100%", "25%");
        await Add(PdfCoreAnnotationKind.TextNote, 480);
        Check(!_strokeWidthButton.IsEnabled && !_opacityButton.IsEnabled && !_dashButton.IsEnabled, "A note offers a style");

        var drawnBefore = _annotationState!.Annotations.Count;
        Arm(AnnotationKind.Shape);
        await Choose(_strokeWidthButton, "1 pt", "8 pt");
        await Choose(_dashButton, "Solid", "Dashed");
        Arm(AnnotationKind.Ink);
        await Choose(_opacityButton, "100%", "75%");
        Check(_drawingStyles.For(AnnotationKind.Shape) == new AnnotationStyle(100, new(8, DashPattern.Dashed)), "The ink tool changed the shape tool");
        Arm(AnnotationKind.Highlight);
        Check(!_strokeWidthButton.IsEnabled && !_opacityButton.IsEnabled && !_dashButton.IsEnabled, "A markup tool offers a style");
        Check(_annotationState.Annotations.Count == drawnBefore && _annotationState.Annotations.All(annotation => annotation.Style?.Stroke?.WidthPt != 8), "Choosing a tool's style changed the page");
        // What a drag with each tool leaves when the button comes up.
        await CommitPlacementAsync(0, AnnotationKind.Shape, new PointerDrag(0, new(300, 300), null, AnnotationKind.Shape, null) { Current = new(400, 360) });
        Check(_annotationState.Annotations.Last().Style == _drawingStyles.For(AnnotationKind.Shape), "The shape was not drawn in its tool's style");
        var trace = new InkPointerTrace(new AnnotationPoint(300, 200));
        trace.Append(new AnnotationPoint(350, 220));
        await CommitPlacementAsync(0, AnnotationKind.Ink, new PointerDrag(0, new(300, 200), null, AnnotationKind.Ink, null) { Current = new(350, 220), Trace = trace });
        Check(_annotationState.Annotations.Last().Style == new AnnotationStyle(75, new(1, DashPattern.Solid)), "The ink was not drawn in its tool's style");
        await ApplyHistoryAndMetadataAsync(true);
        Check(_annotationState!.Annotations.Count == drawnBefore + 1, "A styled stroke is more than one undo step");
        Arm(null);

        var saved = await _facade.ShareBytesAsync(_session!.SessionId);
        Check(saved.IsSuccess, "The document was not written");
        var file = System.Text.Encoding.Latin1.GetString(saved.Value!);
        foreach (var part in new[] { @"/CA 0\.5\b", @"/CA 0\.25\b", @"/W 4\b", @"/W 6\b", @"/D ?\[ ?12 12 ?\]", @"/D ?\[ ?6 12 ?\]" })
            Check(System.Text.RegularExpressions.Regex.IsMatch(file, part), "The saved file does not hold " + part);
    }
}
