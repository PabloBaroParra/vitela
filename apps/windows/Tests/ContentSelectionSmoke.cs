using System.Text;
using Microsoft.UI.Xaml;
using Pdf.Windows.Facade;

namespace Pdf.Windows;

// Opt-in native runtime harness (B25 T-208), the same replacement-entry-point
// pattern as the other smoke tests: a client box (a stroked frame with two
// lines inside), a logo beside it and a page footer, driven through the real
// canvas gesture code and the real core.
public partial class App : Application
{
    private MainWindow? _window;
    public App() => BundledPdfium.PointCoreAtBundledLibrary();

    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var output = Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")
            ?? throw new InvalidOperationException("Set VITELA_SMOKE_OUTPUT to an existing directory.");
        _window = new MainWindow();
        _window.Activate();
        try
        {
            await _window.ContentSelectionSmokeAsync(output);
            File.WriteAllText(Path.Combine(output, "content-selection-smoke.log"),
                "PASS a marquee from empty page gathers the frame and both lines it touches and not the logo or footer; "
                + "SHIFT+click adds the logo and takes it out again; a drag inside the selection moves all of it, which "
                + "stays selected where it landed; a second drag folds into the first, so one undo takes both back; the "
                + "save reopens with every member moved; a marquee over the page and Delete empty it in one undo step; "
                + "a click on empty page selects nothing; Ctrl+D copies the selection a step down and right, selects the "
                + "copy and cascades, one undo step each, and duplicates a lone image as an image; Ctrl+drag drops a copy of an image, a shape, a text "
                + "or several items and leaves the original, and Escape cancels it.");
        }
        catch (Exception error) { File.WriteAllText(Path.Combine(output, "content-selection-smoke.log"), "FAIL " + error); }
        finally { _window.Close(); }
    }
}

public sealed partial class MainWindow
{
    private static readonly AnnotationPoint EmptyAboveTable = new(250, 700);

    internal async Task ContentSelectionSmokeAsync(string output)
    {
        for (var attempt = 0; Content.XamlRoot is null && attempt < 100; attempt++) await Task.Delay(50);
        if (Content.XamlRoot is null) throw new Exception("Window did not load.");
        await OpenSelectionSmokeAsync(TablePdf());
        SetContentEditMode(true);
        var original = await PageSnapshotAsync();

        // A marquee from empty page across the client box.
        await MarqueeAsync(EmptyAboveTable, new AnnotationPoint(520, 590));
        RequireSelection("after the marquee", blocks: 2, images: 0, paths: 1);

        // SHIFT+click on the logo adds it; a second one takes it out.
        _contentPressShift = true;
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(130, 640), null!);
        RequireSelection("after SHIFT+click on the logo", blocks: 2, images: 1, paths: 1);
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(130, 640), null!);
        RequireSelection("after a second SHIFT+click", blocks: 2, images: 0, paths: 1);
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(130, 640), null!);
        _contentPressShift = false;

        // A drag inside the selection — on an empty cell — moves all of it.
        await DragSelectionAsync(new AnnotationPoint(450, 610), new AnnotationPoint(450, 410));
        RequireSelection("after the drag", blocks: 2, images: 1, paths: 1);
        var once = await PageSnapshotAsync();
        RequireShifted(original, once, dx: 0, dy: -200, footerMoves: false, "after the drag");

        // Dragged again before a save: one undo step for both.
        await DragSelectionAsync(new AnnotationPoint(450, 410), new AnnotationPoint(480, 410));
        var twice = await PageSnapshotAsync();
        RequireShifted(original, twice, dx: 30, dy: -200, footerMoves: false, "after the second drag");

        var file = Path.Combine(output, "content-selection-fixture.pdf");
        var saved = await _facade.SaveToDestinationAsync(_session!.SessionId, bytes => File.WriteAllBytesAsync(file, bytes));
        if (!saved.IsSuccess) throw new Exception(saved.Error!.Message);
        await ApplyHistoryAsync(true);
        RequireShifted(original, await PageSnapshotAsync(), dx: 0, dy: 0, footerMoves: false, "after one undo");

        await OpenSelectionSmokeAsync(await File.ReadAllBytesAsync(file));
        RequireShifted(original, await PageSnapshotAsync(), dx: 30, dy: -200, footerMoves: false, "in the reopened save");

        // A marquee over the whole page, then Delete: one step empties it.
        await OpenSelectionSmokeAsync(TablePdf());
        SetContentEditMode(true);
        await MarqueeAsync(new AnnotationPoint(5, 787), new AnnotationPoint(607, 5));
        RequireSelection("over the whole page", blocks: 3, images: 1, paths: 1);
        await DeleteContentSelectionAsync();
        var emptied = (await _facade.PageContentAsync(_session!.SessionId, 0)).Value!;
        if (emptied.TextRuns.Count + emptied.Images.Count + emptied.Paths.Count != 0)
            throw new Exception($"Delete left items on the page. Status: {AnnotationStatus.Text}");
        if (_contentSelection is not null) throw new Exception("The deleted selection stayed selected.");
        await ApplyHistoryAsync(true);
        RequireShifted(original, await PageSnapshotAsync(), dx: 0, dy: 0, footerMoves: false, "after undoing Delete");

        // A click on empty page selects nothing.
        _contentPointerDown = true;
        await BeginContentGestureAsync(_slots[0], 0, EmptyAboveTable, null!);
        _contentPointerDown = false;
        await CompleteContentSelectionGestureAsync(EmptyAboveTable, dragging: false);
        if (_contentSelection is not null) throw new Exception("A click on empty page selected something.");

        // Ctrl+D: a copy one step down and right, selected, so a second one
        // cascades; each is one undo step, and the clip Ctrl+C holds stays.
        await DuplicateSelectedContentAsync();
        if (_annotationState!.CanUndo) throw new Exception("With nothing selected Ctrl+D did something.");
        await MarqueeAsync(new AnnotationPoint(90, 787), new AnnotationPoint(520, 590));
        RequireSelection("before Ctrl+D", blocks: 2, images: 1, paths: 1);
        for (var copy = 1; copy <= 2; copy++)
        {
            await DuplicateSelectedContentAsync();
            RequireSelection($"after Ctrl+D number {copy}", blocks: 2, images: 1, paths: 1);
            var (frame, logo) = (_contentSelection!.Paths[0].Bounds, _contentSelection.Images[0].Bounds);
            if (Math.Abs(frame.X - (original.Frame.X + 10 * copy)) > 0.05 || Math.Abs(frame.Y - (original.Frame.Y - 10 * copy)) > 0.05
                || Math.Abs(logo.X - (original.Logo.X + 10 * copy)) > 0.05)
                throw new Exception($"Copy {copy} is at {frame} and {logo}.");
            if (AnnotationStatus.Text != "Duplicated 4 items. Changes are pending save.") throw new Exception($"Ctrl+D says {AnnotationStatus.Text}");
        }
        if (_contentClip is not null) throw new Exception("Ctrl+D took the clip Ctrl+V pastes.");
        await ApplyHistoryAsync(true);
        if ((await _facade.PageContentAsync(_session!.SessionId, 0)).Value!.Paths.Count != 2) throw new Exception("One undo did not take back one copy.");
        await ApplyHistoryAsync(true);
        RequireShifted(original, await PageSnapshotAsync(), dx: 0, dy: 0, footerMoves: false, "after undoing both copies");

        // One image alone stays an image selection, and is duplicated too.
        await MarqueeAsync(new AnnotationPoint(90, 670), new AnnotationPoint(170, 610));
        await DuplicateSelectedContentAsync();
        if (_contentSelection is not null || _selectedContentImage is not { } twin || Math.Abs(twin.Bounds.X - original.Logo.X - 10) > 0.05)
            throw new Exception($"The copied logo is not selected. Status: {AnnotationStatus.Text}");
        if (AnnotationStatus.Text != "Duplicated 1 item. Changes are pending save.") throw new Exception($"Ctrl+D says {AnnotationStatus.Text}");
        await DragCopySmokeAsync(original);
    }

    /// <summary>Ctrl+drag of an image, a shape, a text and several items: the original stays, the copy lands at the release, one undo step each.</summary>
    private async Task DragCopySmokeAsync(PageSnapshot original)
    {
        await OpenSelectionSmokeAsync(TablePdf());
        SetContentEditMode(true);
        AnnotationPoint onLogo = new(130, 640), onFrame = new(300, 640), onText = new(312, 653), onCell = new(450, 610);
        static AnnotationPoint Moved(AnnotationPoint from) => new(from.X + 40, from.Y - 200);

        foreach (var (what, from, release) in new (string, AnnotationPoint, Func<AnnotationPoint, Task>)[]
        {
            ("the logo", onLogo, CompleteContentImageDragAsync), ("the frame", onFrame, CompleteContentPathDragAsync),
            ("a text", onText, to => CompleteTextBlockGestureAsync(to, dragging: true)),
        })
        {
            _contentPointerDown = true;
            await BeginContentGestureAsync(_slots[0], 0, from, null!);
            _dragCopies = true;
            _contentPointerDown = false;
            await release(Moved(from));
            _dragCopies = false;
            await RequireDraggedCopyAsync(what, original, 1);
            // The copy is picked up again and moved, not copied: still the same step.
            if (what == "a text") await DragSelectionAsync(Moved(from), new AnnotationPoint(from.X + 60, from.Y - 200));
            await ApplyHistoryAsync(true);
            RequireShifted(original, await PageSnapshotAsync(), dx: 0, dy: 0, footerMoves: false, $"after undoing the copy of {what}");
        }

        await MarqueeAsync(new AnnotationPoint(90, 787), new AnnotationPoint(520, 590));
        _dragCopies = true;
        await DragSelectionAsync(onCell, Moved(onCell));
        RequireSelection("after Ctrl+dragging four items", blocks: 2, images: 1, paths: 1);
        await RequireDraggedCopyAsync("four items", original, 4);
        await ApplyHistoryAsync(true);

        // A Ctrl+click that barely moves, and a drag Escape cancels, record nothing.
        await BeginContentGestureAsync(_slots[0], 0, onLogo, null!);
        await CompleteContentImageDragAsync(new AnnotationPoint(onLogo.X + 0.5, onLogo.Y));
        await BeginContentGestureAsync(_slots[0], 0, onLogo, null!);
        ContinueContentImageGesture(0, Moved(onLogo));
        if (CopiedOriginal(0) != original.Logo) throw new Exception("The original is not outlined while its copy is dragged.");
        if (!CancelObjectDrag() || CancelObjectDrag() || AnnotationStatus.Text != "Drag cancelled.") throw new Exception($"Escape did not cancel the drag. Status: {AnnotationStatus.Text}");
        await CompleteContentImageDragAsync(Moved(onLogo));
        foreach (var cancel in new[] { false, true })
        {
            ClearTextBlockSelection();
            _contentPointerDown = true;
            await BeginContentGestureAsync(_slots[0], 0, onText, null!);
            _contentPointerDown = false;
            ContinueTextBlockGesture(_slots[0], 0, Moved(onText));
            if (cancel && !CancelObjectDrag()) throw new Exception("Escape did not cancel the drag of a text.");
            await CompleteTextBlockGestureAsync(cancel ? Moved(onText) : new AnnotationPoint(onText.X + 0.5, onText.Y), dragging: true);
            if (_selectedTextBlock is null != cancel) throw new Exception("A text dragged back to where it was is not selected as a click selects it.");
        }
        _dragCopies = false;
        if (_annotationState!.CanUndo) throw new Exception("A cancelled drag or a click recorded something.");
    }

    private async Task RequireDraggedCopyAsync(string what, PageSnapshot original, int items)
    {
        var content = (await _facade.PageContentAsync(_session!.SessionId, 0)).Value!;
        var boxes = content.TextRuns.Select(run => run.Bounds).Concat(content.Images.Select(image => image.Bounds)).Concat(content.Paths.Select(path => path.Bounds)).ToArray();
        var before = new[] { original.Cliente, original.Domingo, original.Footer, original.Logo, original.Frame };
        bool Holds(AnnotationRect box) => boxes.Any(other => Math.Abs(other.X - box.X) < 0.05 && Math.Abs(other.Y - box.Y) < 0.05);
        var landed = before.Count(box => Holds(new(box.X + 40, box.Y - 200, box.Width, box.Height)));
        if (!before.All(Holds) || landed != items || boxes.Length != before.Length + items)
            throw new Exception($"Ctrl+dragging {what} left {string.Join("; ", boxes.AsEnumerable())}. Status: {AnnotationStatus.Text}");
        if (AnnotationStatus.Text != $"Duplicated {items} item{(items == 1 ? "" : "s")}. Changes are pending save.") throw new Exception($"Ctrl+dragging {what} says {AnnotationStatus.Text}");
    }

    private async Task MarqueeAsync(AnnotationPoint from, AnnotationPoint to)
    {
        _contentPointerDown = true;
        await BeginContentGestureAsync(_slots[0], 0, from, null!);
        if (_selectionGesture is not { Kind: SelectionGestureKind.Marquee })
            throw new Exception($"A press at {from} did not start a marquee. Status: {AnnotationStatus.Text}");
        ContinueContentSelectionGesture(_slots[0], 0, to);
        _contentPointerDown = false;
        await CompleteContentSelectionGestureAsync(to, dragging: true);
    }

    private async Task DragSelectionAsync(AnnotationPoint from, AnnotationPoint to)
    {
        _contentPointerDown = true;
        await BeginContentGestureAsync(_slots[0], 0, from, null!);
        if (_selectionGesture is not { Kind: SelectionGestureKind.Drag })
            throw new Exception($"A press at {from} inside the selection did not start a drag. Status: {AnnotationStatus.Text}");
        ContinueContentSelectionGesture(_slots[0], 0, to);
        _contentPointerDown = false;
        await CompleteContentSelectionGestureAsync(to, dragging: true);
    }

    private void RequireSelection(string when, int blocks, int images, int paths)
    {
        if (_contentSelection is not { } selection
            || selection.Blocks.Count != blocks || selection.Images.Count != images || selection.Paths.Count != paths)
        {
            throw new Exception($"The selection {when} is {_contentSelection?.Blocks.Count}/{_contentSelection?.Images.Count}/"
                + $"{_contentSelection?.Paths.Count}, not {blocks}/{images}/{paths}. Status: {AnnotationStatus.Text}");
        }
    }

    private sealed record PageSnapshot(AnnotationRect Cliente, AnnotationRect Domingo, AnnotationRect Footer,
        AnnotationRect Logo, AnnotationRect Frame);

    private async Task<PageSnapshot> PageSnapshotAsync()
    {
        var content = (await _facade.PageContentAsync(_session!.SessionId, 0)).Value!;
        AnnotationRect Text(string text) => content.TextBlocks.Single(block => block.Text == text).Bounds;
        return new(Text("Cliente"), Text("Domingo"), Text("Pag 1"), content.Images.Single().Bounds, content.Paths.Single().Bounds);
    }

    private static void RequireShifted(PageSnapshot from, PageSnapshot to, double dx, double dy, bool footerMoves, string when)
    {
        static bool Shifted(AnnotationRect a, AnnotationRect b, double dx, double dy) =>
            Math.Abs(b.X - (a.X + dx)) < 0.05 && Math.Abs(b.Y - (a.Y + dy)) < 0.05;
        var pairs = new[] { (from.Cliente, to.Cliente), (from.Domingo, to.Domingo), (from.Logo, to.Logo), (from.Frame, to.Frame) };
        if (!pairs.All(pair => Shifted(pair.Item1, pair.Item2, dx, dy)))
            throw new Exception($"The members {when} are {to}, not {from} shifted by ({dx}, {dy}).");
        if (!Shifted(from.Footer, to.Footer, footerMoves ? dx : 0, footerMoves ? dy : 0))
            throw new Exception($"The footer {when} is {to.Footer}, not {from.Footer}.");
    }

    private async Task OpenSelectionSmokeAsync(byte[] bytes)
    {
        var opened = await _facade.OpenAsync(new DocumentSource("Content selection smoke", bytes), discardPendingEdits: true);
        if (!opened.IsSuccess) throw new Exception(opened.Error!.Message);
        ShowOpenedDocument(opened.Value!);
        await RefreshAnnotationStateAsync();
        for (var attempt = 0; _slots.Count == 0 && attempt < 100; attempt++) await Task.Delay(50);
        if (_slots.Count == 0) throw new Exception("Pages were not laid out.");
    }

    /// <summary>A client box — a stroked frame with two lines inside — a logo to its left and a footer.</summary>
    private static byte[] TablePdf()
    {
        const string content = "0.5 w 300 600 200 80 re S "
            // 30pt apart, past the 2.4 em a paragraph allows: two blocks, not one.
            + "BT /F1 12 Tf 310 650 Td (Cliente) Tj 0 -30 Td (Domingo) Tj ET "
            + "q 60 0 0 40 100 620 cm /Im1 Do Q "
            + "BT /F1 10 Tf 300 40 Td (Pag 1) Tj ET";
        string[] objects =
        [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /Im1 6 0 R >> >> >>",
            $"<< /Length {content.Length} >>\nstream\n{content}\nendstream",
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
            "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /Length 1 >>\nstream\nx\nendstream",
        ];
        var pdf = new StringBuilder("%PDF-1.7\n");
        var offsets = new List<int>();
        for (var index = 0; index < objects.Length; index++)
        {
            offsets.Add(pdf.Length);
            pdf.Append($"{index + 1} 0 obj\n{objects[index]}\nendobj\n");
        }
        var xref = pdf.Length;
        pdf.Append($"xref\n0 {objects.Length + 1}\n0000000000 65535 f \n");
        foreach (var offset in offsets) pdf.Append($"{offset:D10} 00000 n \n");
        pdf.Append($"trailer\n<< /Size {objects.Length + 1} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n");
        return Encoding.ASCII.GetBytes(pdf.ToString());
    }
}
