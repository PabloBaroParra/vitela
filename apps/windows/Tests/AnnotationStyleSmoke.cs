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
            File.AppendAllText(log, "PASS each menu changes the selected shape as one undo step, marks what it has and redraws it; the page draws the width, dash and opacity; text markup offers only opacity, a note none; an armed tool draws in the style chosen for it, each tool its own, and the next run finds it; a duplicate is one step away and one undo step, and Ctrl+drag drops one where it ends; Keep tool selected holds the tool until Escape; a saved file keeps the style.");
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
        // Its own file: the reader's real presets are neither read nor changed.
        var presetFile = System.IO.Path.Combine(Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")!, "drawing-presets.txt");
        File.Delete(presetFile);
        UseDrawingPresets(new DrawingPresetStore(presetFile));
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
        Check(_armedAnnotation == AnnotationKind.Highlight, "Calling the placement directly must not disarm");

        // Off by default; kept while it is on, except for a drawn signature.
        Check(_keepToolButton.IsChecked == false && _keepToolButton.ActualWidth > 0, "Keep tool selected must be shown and off");
        Arm(AnnotationKind.Ink);
        ReleasePlacedTool();
        Check(_armedAnnotation is null && InkButton.IsChecked == false, "A placed tool must be released");
        new ToggleButtonAutomationPeer(_keepToolButton).Toggle();
        Arm(AnnotationKind.Ink);
        ReleasePlacedTool();
        Check(_armedAnnotation == AnnotationKind.Ink && InkButton.IsChecked == true, "The tool was not kept");
        _pointerDrag = new PointerDrag(0, new(300, 300), null, AnnotationKind.Ink, null);
        Check(DisarmOnEscape() && _armedAnnotation is null && _pointerDrag is null && InkButton.IsChecked == false, "Escape must release the tool and drop the stroke");
        Check(!DisarmOnEscape(), "Escape with no tool must be left to others");
        Arm(AnnotationKind.Ink);
        SetBusy(true);
        Check(DisarmOnEscape() && _armedAnnotation is null, "Escape must release the tool while the window is busy");
        SetBusy(false);
        ArmDrawnSignature(_session!.SessionId, [1]);
        ReleasePlacedTool();
        Check(_armedAnnotation is null && _armedStampImage is null, "A drawn signature is placed once");
        new ToggleButtonAutomationPeer(_keepToolButton).Toggle();

        // Ctrl+D's copy: moved, selected, one undo step, and on from the last one.
        static List<string> Labels(IReadOnlyList<IReadOnlyList<ContextMenuEntry>> sections) => [.. sections.SelectMany(section => section).Where(entry => entry.Enabled).Select(entry => entry.Label)];
        var source = await Add(PdfCoreAnnotationKind.Shape, 500);
        var held = _annotationState!.Annotations.Count;
        Check(Labels(AnnotationMenuSections()).Contains("Duplicate"), "The annotation menu does not offer Duplicate");
        SetBusy(true);
        await DuplicateSelectedAnnotationAsync();
        Check(_annotationState.Annotations.Count == held, "A copy was made while the window is busy");
        SetBusy(false);
        await DuplicateSelectedAnnotationAsync();
        Check(_annotationState.Annotations.Count == held + 1, "Duplicate did not add one annotation");
        var copy = Selected();
        Check(copy.Id != source.Id && copy.Style == source.Style && copy.Color == source.Color && copy.Rect == source.Rect! with { X = source.Rect!.X + 10, Y = source.Rect.Y - 10 }, "The copy is not the original one step away");
        await DuplicateSelectedAnnotationAsync();
        Check(Selected().Rect!.X == source.Rect.X + 20, "A second copy does not go on from the first");
        await ApplyHistoryAndMetadataAsync(true);
        await ApplyHistoryAndMetadataAsync(true);
        Check(_annotationState!.Annotations.Count == held && !CanDuplicateAnnotation, "Each copy must be one undo step");

        // Ctrl+drag: the original stays, drawn under its copy; without Ctrl it is a move, and Escape records neither.
        PointerDrag Dragged(double dx, Corner? corner = null) => new(0, new(source.Rect.X + 5, source.Rect.Y + 5), source, null, corner) { Current = new(source.Rect.X + 5 + dx, source.Rect.Y + 5) };
        int Drawn(PointerDrag drag, bool copies)
        {
            (_pointerDrag, _dragCopies) = (drag, copies);
            RedrawAnnotations();
            return _slots[0].Annotations.Children.Count;
        }
        _selectedAnnotationId = source.Id;
        var moving = Drawn(Dragged(60), copies: false);
        Check(Drawn(Dragged(60), copies: true) > moving && Drawn(Dragged(60, Corner.TopRight), copies: true) == moving, "The original is not drawn while its copy is dragged, or a resize copies");
        Check(CancelObjectDrag() && _pointerDrag is null && !CancelObjectDrag() && _annotationState.Annotations.Count == held, "Escape did not cancel the drag of an annotation");
        await DropAnnotationAsync(source, Dragged(0.5));
        Check(_annotationState.Annotations.Count == held && Selected() is var kept && kept.Id == source.Id && kept.Rect == source.Rect, "A Ctrl+click made a copy");
        await DropAnnotationAsync(source, Dragged(60));
        Check(_annotationState.Annotations.Count == held + 1 && Selected().Rect == source.Rect with { X = source.Rect.X + 60 } && _annotationState.Annotations.Any(annotation => annotation.Id == source.Id && annotation.Rect == source.Rect), "Ctrl+drag did not leave the original and drop a copy where it ended");
        await ApplyHistoryAndMetadataAsync(true);
        Check(_annotationState!.Annotations.Count == held, "Ctrl+drag must be one undo step");
        _dragCopies = false;
        await DropAnnotationAsync(source, Dragged(60));
        Check(_annotationState.Annotations.Count == held && _annotationState.Annotations.Single(annotation => annotation.Id == source.Id).Rect!.X == source.Rect.X + 60, "A plain drag does not move the annotation");
        await ApplyHistoryAndMetadataAsync(true);

        // An arrow moves it as a drag does, right and down as displayed: PDF's y runs up.
        _selectedAnnotationId = source.Id;
        Check(SelectedForNudge() is { Mode: "annotation" }, "The arrows do not reach the annotation");
        await NudgeAsync((1, 10));
        Check(Selected().Rect == source.Rect with { X = source.Rect.X + 1, Y = source.Rect.Y - 10 }, $"The arrows moved it to {Selected().Rect}");
        await ApplyHistoryAndMetadataAsync(true);
        Check(_annotationState!.Annotations.Single(annotation => annotation.Id == source.Id).Rect == source.Rect, "An arrow press must be one undo step");

        // The order: a copy half over the original goes under it, and only its place among the annotations changes.
        await DuplicateAnnotationAsync(_annotationState.Annotations.Single(annotation => annotation.Id == source.Id), 10, 0);
        var over = Selected();
        ulong[] Order() => [.. _annotationState!.Annotations.Select(annotation => annotation.Id)];
        var before = Order();
        Check(AnnotationMenuSections().SelectMany(section => section).Count(entry => entry.Enabled && entry.Shortcut is not null) >= 5, "The annotation's menu does not offer the order");
        await RestackSelectedAnnotationAsync(ContentRestack.ToFront);
        Check(AnnotationStatus.Text == "It is already in front." && Order().SequenceEqual(before), $"The front copy went further: {AnnotationStatus.Text}");
        await RestackSelectedAnnotationAsync(ContentRestack.Backward);
        Check(AnnotationStatus.Text == "Sent backward." && Array.IndexOf(Order(), over.Id) < Array.IndexOf(Order(), source.Id) && Selected().Id == over.Id && Selected().Rect == over.Rect, $"The copy {over.Id} is not under its original {source.Id}: {string.Join(' ', before)} became {string.Join(' ', Order())}, selected {Selected()} was {over}");
        await ApplyHistoryAndMetadataAsync(true);
        Check(Order().SequenceEqual(before), "An order must be one undo step");
        await ApplyHistoryAndMetadataAsync(true);
        _selectedAnnotationId = source.Id;

        _selectedAnnotationId = source.Id;
        SetContentEditMode(true);
        Check(!CanDuplicateAnnotation, "Ctrl+D acts on an annotation while the page's content is edited");
        SetContentEditMode(false);

        // What the next run finds.
        UseDrawingPresets(new DrawingPresetStore(presetFile));
        Check(_drawingStyles.For(AnnotationKind.Shape) == new AnnotationStyle(100, new(8, DashPattern.Dashed)) && _drawingStyles.For(AnnotationKind.Ink) == new AnnotationStyle(75, new(1, DashPattern.Solid)), "The drawing styles were not remembered");

        var saved = await _facade.ShareBytesAsync(_session!.SessionId);
        Check(saved.IsSuccess, "The document was not written");
        var file = System.Text.Encoding.Latin1.GetString(saved.Value!);
        foreach (var part in new[] { @"/CA 0\.5\b", @"/CA 0\.25\b", @"/W 4\b", @"/W 6\b", @"/D ?\[ ?12 12 ?\]", @"/D ?\[ ?6 12 ?\]" })
            Check(System.Text.RegularExpressions.Regex.IsMatch(file, part), "The saved file does not hold " + part);
    }
}
