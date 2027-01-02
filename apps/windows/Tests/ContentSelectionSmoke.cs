using System.Text;
using Microsoft.UI.Xaml;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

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
                + "or several items and leaves the original, and Escape cancels it; the position and size fields read and type a selection's box; its buttons center, align and space it and match sizes; "
                + "a group is picked whole by a press, SHIFT, a marquee and a right click, moves as one, is aligned as one, outlives an undo and is let go of, none of it an edit, and a double click still opens its text; "
                + "a move that renumbers the page leaves no part of a group selected.");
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
        await GeometrySmokeAsync(original);
        await GroupSmokeAsync(original);
        await RenumberedMoveSmokeAsync();
    }

    /// <summary>
    /// A move the core can only record over a new base numbers the page's items
    /// afresh: nothing may stay selected by the old ids, where part of a group
    /// would be, and a press takes the whole group again. An image drawn inline
    /// and replaced is such an item; the line added is the one renumbered.
    /// </summary>
    private async Task RenumberedMoveSmokeAsync()
    {
        AnnotationPoint onText = new(312, 653), moved = new(332, 453);
        await OpenSelectionSmokeAsync(TablePdf("BI /W 1 /H 1 /CS /RGB /BPC 8 ID abc EI"));
        SetContentEditMode(true);
        var sessionId = _session!.SessionId;
        var target = await _facade.PrepareTextInsertionAsync(sessionId, 0);
        if (!target.IsSuccess) throw new Exception(target.Error!.Message);
        var inserted = await _facade.InsertTextRunAsync(sessionId, target.Value!, "Nuevo", 400, 650, 12);
        if (!inserted.IsSuccess) throw new Exception(inserted.Error!.Message);
        var logo = (await _facade.PageContentAsync(sessionId, 0)).Value!.Images.Single();
        var replaced = await _facade.ReplaceContentImageAsync(sessionId, logo, Convert.FromBase64String(
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="));
        if (!replaced.IsSuccess) throw new Exception(replaced.Error!.Message);
        await RefreshAnnotationStateAsync();
        await RereadPageContentAsync(0);

        // Every item but the footer, as one group.
        await MarqueeAsync(new AnnotationPoint(90, 787), new AnnotationPoint(520, 590));
        var count = _contentSelection!.Count;
        var grouped = await _facade.GroupContentSelectionAsync(sessionId, _pageContent[0].Content!, _contentSelection, together: true);
        if (!grouped.IsSuccess) throw new Exception(grouped.Error!.Message);
        await RereadPageContentAsync(0);

        var generation = _contentBaseGeneration;
        await DragSelectionAsync(onText, moved);
        if (_contentBaseGeneration == generation) throw new Exception($"The move did not renumber the page. Status: {AnnotationStatus.Text}");
        if (_contentSelection is { } left) throw new Exception($"After a move that renumbered the page {left.Count} of {count} items stayed selected.");
        SelectGroupAt(_slots[0], 0, moved);
        if (_contentSelection?.Count != count) throw new Exception($"A press on the moved group takes {_contentSelection?.Count ?? 0} of {count} items.");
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

    /// <summary>The handle over the logo, and over it and the frame: a drag turns the outline and the release records one step; a click, Escape and text record none.</summary>
    private async Task TurnHandleSmokeAsync(PageSnapshot original)
    {
        AnnotationPoint HandlePoint()
        {
            var bounds = Turnable()!.Value.Bounds;
            var at = PlaceTurnHandle(_slots[0], 0, bounds).At;
            return _facade.PointToPdf(at, PlacementOf(_slots[0], 0));
        }
        async Task Grab()
        {
            await Task.Delay(100);
            await BeginContentGestureAsync(_slots[0], 0, HandlePoint(), null!);
            if (_turnDrag is null) throw new Exception("A press on the handle does not take hold of it.");
        }
        int Handles() => _slots[0].Content.Children.OfType<Microsoft.UI.Xaml.Shapes.Rectangle>().Count(shape => shape.RadiusX == TurnHandle.RadiusPx);

        ClearSingleContentSelection();
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(130, 640), null!);
        await CompleteContentImageDragAsync(new AnnotationPoint(130, 640));
        if (Handles() != 1) throw new Exception($"{Handles()} handles over the logo.");
        // To its right, a little off: it clings to the quarter. The logo is not drawn where it lies meanwhile.
        await Grab();
        ContinueTurn(0, new AnnotationPoint(200, 641), steps: false);
        if (_turnDrag is not { Moved: true, Turn: 90 } || _turnReading.Text != "90°" || _turnLabel!.Parent is null || !IsTurning(0))
            throw new Exception($"The drag turns by {_turnDrag?.Turn} and reads {_turnReading.Text}.");
        if (!CancelObjectDrag() || _turnDrag is not null || _turnLabel.Parent is not null || Handles() != 1) throw new Exception("Escape did not let go of the handle.");
        // Armed, a press is for the insertion; two clicks on it open no editor; a drag does not outlive the document's state.
        SetContentInsertMode(ContentInsertKind.Text);
        if (Handles() != 0) throw new Exception("The handle shows while an insertion is armed.");
        SetContentInsertMode(null);
        if (Handles() != 1) throw new Exception("The handle does not come back once disarmed.");
        await OpenContentEditorOnDoubleTapAsync(0, HandlePoint());
        if (ContentEditorOpen || _selectedContentImage is null) throw new Exception("A double click on the handle was taken for one on the page.");
        await Grab();
        await CompleteTurnAsync();
        if (UndoButton.IsEnabled) throw new Exception("A cancelled turn or a click on the handle recorded something.");
        await Grab();
        ContinueTurn(0, new AnnotationPoint(190, 700), steps: true);
        AnnotationStatus.Text = "";
        await CompleteTurnAsync();
        if (AnnotationStatus.Text != "Rotated." || _selectedContentImage?.Turn is not { } turn || Math.Abs(turn.Degrees - 45) > 0.01)
            throw new Exception($"The logo is at {_selectedContentImage?.Turn}. Status: {AnnotationStatus.Text}");
        if (Handles() != 1) throw new Exception("The handle is gone after a turn.");
        await ApplyHistoryAsync(true);

        await MarqueeAsync(new AnnotationPoint(60, 787), new AnnotationPoint(520, 590));
        if (Turnable() is not null || Handles() != 0) throw new Exception("A selection with text has a rotation handle.");
        SetContentSelection(_contentSelection!.Blocks.Aggregate(_contentSelection, (all, block) => all.Toggle(block)));
        RequireSelection("of the logo and the frame", blocks: 0, images: 1, paths: 1);
        var middle = Turnable()!.Value.Bounds;
        await Grab();
        ContinueTurn(0, new AnnotationPoint(middle.X + middle.Width + 40, middle.Y + middle.Height / 2), steps: false);
        AnnotationStatus.Text = "";
        await CompleteTurnAsync();
        RequireSelection("after turning them a quarter", blocks: 0, images: 1, paths: 1);
        // The logo was on the left of them: a quarter clockwise has it at the top.
        var above = (await PageSnapshotAsync()).Logo;
        var (away, up) = (middle.X + middle.Width / 2 - original.Logo.X - original.Logo.Width / 2, above.Y + above.Height / 2 - middle.Y - middle.Height / 2);
        if (AnnotationStatus.Text != "Rotated." || away < 1 || Math.Abs(up - away) > 0.05) throw new Exception($"The logo of the two went to {above}. Status: {AnnotationStatus.Text}");
        // An undo lets go of the handle: the turn would be from where things no longer are.
        await Grab();
        ContinueTurn(0, HandlePoint() with { X = middle.X }, steps: false);
        var undone = ApplyHistoryAsync(true);
        if (_turnDrag is not null) throw new Exception("An undo leaves a turn under way.");
        await undone;
        RequireShifted(original, await PageSnapshotAsync(), dx: 0, dy: 0, footerMoves: false, "after undoing the turns");
        if (UndoButton.IsEnabled) throw new Exception("Each drag of the handle must be one undo step.");
        await EnsurePageContentAsync(0);
        SelectContent(ContentSelection.Empty(0).Toggle(_pageContent[0].Content!.Images[0]), several: false);
        await Grab();
        ResetContentEditState();
        if (ContentDragging) throw new Exception("A turn outlives what it was of.");
        await EnsurePageContentAsync(0);
    }

    /// <summary>One image is turned to what is typed and then keeps its proportions; a shape is turned by it, and the field reads 0 again.</summary>
    private async Task TypedAngleSmokeAsync(PageSnapshot original)
    {
        async Task Type(string text, string reads, string status)
        {
            await Task.Delay(200);
            AnnotationStatus.Text = "";
            _angleField.Text = text;
            await CommitAngleAsync();
            if (_angleField.Text != reads || AnnotationStatus.Text != status) throw new Exception($"Typed {text}: reads {_angleField.Text}. Status: {AnnotationStatus.Text}");
        }
        ClearSingleContentSelection();
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(130, 640), null!);
        await CompleteContentImageDragAsync(new AnnotationPoint(130, 640));
        await Task.Delay(200);
        _geometryLock.IsChecked = false;
        await Type("30°", "30", "Rotated.");
        if (_selectedContentImage is not { Oblique: true } leaning || _geometryLock.IsEnabled || _geometryLock.IsChecked != true || _obliqueHint!.Visibility != Visibility.Visible)
            throw new Exception("An image at an odd angle does not keep its proportions.");
        await Type("30", "30", "");
        await Type("askew", "30", "That is not an angle. Type degrees, such as 45 or -12.5. The field was put back.");
        var box = leaning.Bounds;
        // A click on the handle, some way off its corner, is no drag.
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(box.X + box.Width - 3, box.Y + 1), null!);
        if (_contentImageDrag?.Corner is null) throw new Exception("The press missed the handle.");
        await CompleteContentImageDragAsync(new AnnotationPoint(box.X + box.Width - 3, box.Y + 1));
        if (_selectedContentImage?.Bounds != box) throw new Exception($"A click on a handle took the image from {box} to {_selectedContentImage?.Bounds}");
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(box.X + box.Width, box.Y), null!);
        await CompleteContentImageDragAsync(new AnnotationPoint(box.X + 2 * box.Width, box.Y));
        if (_selectedContentImage is not { } grown || Math.Abs(grown.Bounds.Width - 2 * box.Width) > 0.05 || Math.Abs(grown.Bounds.Height - 2 * box.Height) > 0.05)
            throw new Exception($"Pulled out of proportion: {box} became {_selectedContentImage?.Bounds}");
        // The dialog has one side follow the other. Cancelled: it is asked only for what it offers.
        var editing = EditImageAsync(ImageAction.Resize);
        Microsoft.UI.Xaml.Controls.ContentDialog? dialog = null;
        for (var attempt = 0; dialog is null && attempt < 100; attempt++)
        {
            await Task.Delay(50);
            dialog = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetOpenPopupsForXamlRoot(Content.XamlRoot).Select(popup => popup.Child).OfType<Microsoft.UI.Xaml.Controls.ContentDialog>().FirstOrDefault();
        }
        if (dialog?.Content is not Microsoft.UI.Xaml.Controls.StackPanel fields) throw new Exception("The resize dialog did not open.");
        var sides = fields.Children.OfType<Microsoft.UI.Xaml.Controls.NumberBox>().ToArray();
        var (wide, high) = (sides[0].Value, sides[1].Value);
        sides[0].Value = wide * 2;
        var followed = sides[1].Value;
        sides[1].Value = high / 2;
        var back = sides[0].Value;
        dialog.Hide();
        await editing;
        if (Math.Abs(followed - 2 * high) > 0.01 || Math.Abs(back - wide / 2) > 0.01) throw new Exception($"{wide} by {high}: the height became {followed}, then the width {back}");
        await Type("0", "0", "Rotated.");
        if (_obliqueHint.Visibility != Visibility.Collapsed || !_geometryLock.IsEnabled || _geometryLock.IsChecked != false) throw new Exception("An upright image does not get its unlocked proportions back.");
        for (var step = 0; step < 3; step++) await ApplyHistoryAsync(true);

        ClearSingleContentSelection();
        for (var attempt = 0; _pageContent[0].Content is null && attempt < 100; attempt++) await Task.Delay(50);
        SelectContent(ContentSelection.Empty(0).Toggle(_pageContent[0].Content!.Paths[0]), several: false);
        await Type("90", "0", "Rotated.");
        // Typed and not entered: a button of the card takes it first.
        _angleField.Text = "-90";
        if (!await SettleGeometryAsync() || _angleField.Text != "0") throw new Exception($"The typed turn was not taken: {_angleField.Text}");
        RequireShifted(original, await PageSnapshotAsync(), dx: 0, dy: 0, footerMoves: false, "after turning the frame and back");
        for (var step = 0; step < 2; step++) await ApplyHistoryAsync(true);
        if (UndoButton.IsEnabled) throw new Exception("Each typed turn must be one undo step.");
    }

    /// <summary>The position and size fields: read in the chosen unit, one undo step each, and refused where a drag would be.</summary>
    private async Task GeometrySmokeAsync(PageSnapshot original)
    {
        // Nothing here may change the reader's own unit.
        var unitFile = System.IO.Path.Combine(System.IO.Path.GetTempPath(), $"vitela-unit-{Guid.NewGuid():N}");
        _measureUnitStore = new(unitFile);
        ChooseMeasureUnit(MeasureUnit.Pt);
        await OpenSelectionSmokeAsync(TablePdf());
        SetContentEditMode(true);
        string Fields() => string.Join(" ", _geometryFields.Select(box => box.IsEnabled ? box.Text : $"({box.Text})"));
        async Task Reads(string expected, string when)
        {
            for (var attempt = 0; Fields() != expected && attempt < 60; attempt++) await Task.Delay(50);
            if (Fields() != expected) throw new Exception($"The fields read {Fields()} {when}, not {expected}. Status: {AnnotationStatus.Text}");
        }
        async Task Type(BoxField field, string text)
        {
            _geometryFields[(int)field].Text = text;
            await CommitGeometryAsync(field);
        }
        await Task.Delay(200);
        if (_geometryCard!.Visibility != Visibility.Collapsed) throw new Exception("The card shows with nothing selected.");

        // The logo: 100, 620, 60 by 40 on a 792 pt page. Its proportion is kept, and its top-left corner.
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(130, 640), null!);
        await CompleteContentImageDragAsync(new AnnotationPoint(130, 640));
        await Reads("100.0 132.0 60.0 40.0", "on the logo");
        if (_geometryCard.Visibility != Visibility.Visible || _geometryLock.IsChecked != true || _geometryTitle.Text != "Image · Page 1") throw new Exception($"The logo's card is {_geometryTitle.Text}");
        await Type(BoxField.X, "150,5");
        await Reads("150.5 132.0 60.0 40.0", "after typing X");
        await Type(BoxField.Width, "90");
        await Reads("150.5 132.0 90.0 60.0", "after typing the width");
        var logo = (await _facade.PageContentAsync(_session!.SessionId, 0)).Value!.Images.Single().Bounds;
        if (Math.Abs(logo.X - 150.5) > 0.01 || Math.Abs(logo.Y - 600) > 0.01 || Math.Abs(logo.Width - 90) > 0.01) throw new Exception($"The typed logo is at {logo}");
        foreach (var wrong in new[] { "abc", "3", "" })
        {
            await Type(BoxField.Height, wrong);
            await Reads("150.5 132.0 90.0 60.0", $"after typing '{wrong}'");
            if (AnnotationStatus.Text != "That value would leave the selection off the page or too small. The field was put back.") throw new Exception($"'{wrong}' says {AnnotationStatus.Text}");
        }

        // Undo and redo: the fields follow the logo, and type on from where it is.
        await ApplyHistoryAsync(true);
        await Reads("150.5 132.0 60.0 40.0", "after undoing the width");
        await ApplyHistoryAsync(true);
        await Reads("100.0 132.0 60.0 40.0", "after undoing X");
        await ApplyHistoryAsync(false);
        await Reads("150.5 132.0 60.0 40.0", "after redoing X");
        await Type(BoxField.Y, "140");
        await Reads("150.5 140.0 60.0 40.0", "after typing on from a redo");

        // Written or left without Enter, a typed value is recorded first, and the window stays busy for the caller.
        _geometryFields[3].Text = "20";
        SetBusy(true);
        if (!await PrepareDocumentLifecycleAsync() || !_isBusy) throw new Exception("Settling the typed value released the window.");
        SetBusy(false);
        await Reads("150.5 140.0 30.0 20.0", "after settling before a save");

        // A refused one stops the save, and says why.
        _geometryFields[3].Text = "3";
        if (await PrepareDocumentLifecycleAsync() || AnnotationStatus.Text != "That value would leave the selection off the page or too small. The field was put back.")
            throw new Exception($"A refused value let the save go on: {AnnotationStatus.Text}");
        await Reads("150.5 140.0 30.0 20.0", "after a value refused before a save");
        _geometryFields[3].Text = "3";
        if (await SettleActiveTabAsync() || AnnotationStatus.Text != "That value would leave the selection off the page or too small. The field was put back.")
            throw new Exception($"A refused value let the tab go: {AnnotationStatus.Text}");

        // One typed in an earlier field while a later one is settled is settled too.
        _geometryFields[1].Text = "141";
        var settling = PrepareDocumentLifecycleAsync();
        _geometryFields[0].Text = "151.5";
        if (!await settling) throw new Exception("A good value stopped the save.");
        await Reads("151.5 141.0 30.0 20.0", "after typing while a save settles");

        // Tabbing on while a value is recorded: the next one waits its turn, and one still being typed is left alone.
        _geometryFields[0].Text = "160";
        var first = CommitGeometryAsync(BoxField.X);
        if (first.IsCompleted) throw new Exception("Nothing was left to wait for.");
        _geometryFields[1].Text = "150";
        var second = CommitGeometryAsync(BoxField.Y);
        _geometryFields[2].Text = "4";
        await first;
        await second;
        await Task.Delay(200);
        await Reads("160.0 150.0 4 20.0", "after two values in a row and half a third");
        _geometryFields[2].Text = "45";
        await CommitGeometryAsync(BoxField.Width);
        await Reads("160.0 150.0 45.0 30.0", "after the third");

        // A value half typed for one selection never lands on the next one.
        _geometryFields[0].Text = "300";
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(300, 640), null!);
        await CompleteContentPathDragAsync(new AnnotationPoint(300, 640));
        await CommitGeometryAsync(BoxField.X);
        await Reads("300.0 112.0 200.0 80.0", "on the frame");
        if (_geometryLock.IsChecked != false) throw new Exception("A shape starts with its proportions locked.");
        await Type(BoxField.Height, "50");
        await Reads("300.0 112.0 200.0 50.0", "after typing the frame's height");

        // Text and several items move; their size is not theirs to type.
        ChooseMeasureUnit(MeasureUnit.In);
        _contentPointerDown = true;
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(312, 653), null!);
        _contentPointerDown = false;
        await CompleteTextBlockGestureAsync(new AnnotationPoint(312, 653), dragging: false);
        await Task.Delay(200);
        if (!_geometryFields[0].IsEnabled || _geometryFields[2].IsEnabled || _geometryLock.IsEnabled || _geometryUnits[0].Text != "in") throw new Exception($"A text offers {Fields()}");
        await Type(BoxField.X, "1");
        var text = (await PageSnapshotAsync()).Cliente;
        if (Math.Abs(text.X - 72) > 0.05 || Math.Abs(text.Y - original.Cliente.Y) > 0.05) throw new Exception($"The typed text is at {text}");
        await MarqueeAsync(new AnnotationPoint(60, 787), new AnnotationPoint(520, 590));
        await Task.Delay(200);
        if (!_geometryFields[1].IsEnabled || _geometryFields[3].IsEnabled) throw new Exception($"Several items offer {Fields()}");
        await Type(BoxField.X, "2");
        text = (await PageSnapshotAsync()).Cliente;
        if (Math.Abs(text.X - 144) > 0.05) throw new Exception($"Several items were typed to {text}");

        for (var step = 0; step < 20 && UndoButton.IsEnabled; step++) await ApplyHistoryAsync(true);
        RequireShifted(original, await PageSnapshotAsync(), dx: 0, dy: 0, footerMoves: false, "after undoing the typed values");
        await ArrangeSmokeAsync(original);

        // The arrows: presses made while one lands add up, and the last bit of the logo stays on the page.
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(130, 640), null!);
        await CompleteContentImageDragAsync(new AnnotationPoint(130, 640));
        FocusPageView();
        if (!NudgeHasKeys() || SelectedForNudge() is null) throw new Exception("The arrows do not reach the logo.");
        var nudging = NudgeAsync((1, 0));
        _ = NudgeAsync((1, 0));
        _ = NudgeAsync((0, 10));
        await nudging;
        logo = (await PageSnapshotAsync()).Logo;
        if (Math.Abs(logo.X - original.Logo.X - 2) > 0.01 || Math.Abs(logo.Y - original.Logo.Y + 10) > 0.01) throw new Exception($"The nudged logo is at {logo}");
        await NudgeAsync((-200, 0));
        if (AnnotationStatus.Text != "The selection cannot leave the page." || (await PageSnapshotAsync()).Logo != logo) throw new Exception($"Nudged off the page: {AnnotationStatus.Text}");
        if (!PageField.Focus(FocusState.Programmatic)) throw new Exception("The page field did not take the focus.");
        if (NudgeHasKeys()) throw new Exception("The arrows were taken from a text field.");
        if (!UndoButton.Focus(FocusState.Programmatic)) throw new Exception("Undo did not take the focus.");
        if (!NudgeHasKeys()) throw new Exception("A focused button keeps the arrows from the selection.");
        ShowHomeView();
        if (NudgeHasKeys()) throw new Exception("The arrows move a selection behind Home.");
        if (CanDuplicateContent) throw new Exception("Ctrl+D copies a selection behind Home.");
        RefreshQuickActions();
        ShowEditorView();
        await Task.Delay(100);
        if (!FocusPageView() || !NudgeHasKeys()) throw new Exception("Back from Home the arrows are gone.");
        if (!_quickDelete.IsEnabled || !_quickCopy.IsEnabled) throw new Exception("Back from Home the selection's bar is off.");
        for (var step = 0; step < 5 && UndoButton.IsEnabled; step++) await ApplyHistoryAsync(true);
        ChooseMeasureUnit(MeasureUnit.Mm);
        File.Delete(unitFile);
    }

    private async Task ArrangeSmokeAsync(PageSnapshot original)
    {
        Task Press(int button, string status) => PressArrangeAsync(button, status);
        // One image: only centering is offered. The page is 612 by 792.
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(130, 640), null!);
        await CompleteContentImageDragAsync(new AnnotationPoint(130, 640));
        await Press(0, "Image moved. Save to keep the change.");
        if (_alignRow!.Visibility != Visibility.Collapsed) throw new Exception("One image offers to be aligned.");
        await Press(1, "Image moved. Save to keep the change.");
        var logo = (await PageSnapshotAsync()).Logo;
        if (Math.Abs(logo.X - 276) > 0.05 || Math.Abs(logo.Y - 376) > 0.05) throw new Exception($"The centered logo is at {logo}");
        await Press(1, "The selection is already centered that way.");
        if (_arrangeButtons.Any(button => button.AllowFocusOnInteraction)) throw new Exception("An arrange button takes the focus.");
        _geometryFields[0].Text = "99999";
        SetBusy(true);
        await Press(0, "");
        if (!_isBusy || _geometryFields[0].Text != "99999") throw new Exception("A button pressed while busy did something.");
        SetBusy(false);
        await Press(0, "That value would leave the selection off the page or too small. The field was put back.");
        for (var step = 0; step < 2; step++) await ApplyHistoryAsync(true);
        // The order: the logo overlaps nothing; the text goes under its frame and stays selected.
        await Press(12, "Nothing above it overlaps it.");
        if (_selectedContentImage is null || UndoButton.IsEnabled) throw new Exception("A refused order dropped the logo or recorded a step.");
        await Press(14, "Brought to front.");
        if (_selectedContentImage?.Bounds != original.Logo) throw new Exception("The logo brought to the front is not selected in its place.");
        await Press(14, "It is already in front.");
        await ApplyHistoryAsync(true);
        ClearSingleContentSelection();
        SelectTextBlock(_pageContent[0].Content!.TextBlocks.Single(block => block.Text.StartsWith("Cliente")));
        await Press(13, "Sent backward.");
        if (_selectedTextBlock?.Text.StartsWith("Cliente") != true) throw new Exception($"The text sent backward is not selected: {_selectedTextBlock?.Text}");
        await Press(13, "Nothing below it overlaps it.");
        if (_selectedTextBlock is null || _transformRow!.Visibility != Visibility.Collapsed) throw new Exception("Text alone offers to be mirrored.");
        RequireShifted(original, await PageSnapshotAsync(), dx: 0, dy: 0, footerMoves: false, "after sending the text backward");
        await ApplyHistoryAsync(true);
        if (UndoButton.IsEnabled) throw new Exception("An order was more than one undo step.");
        // Turned by a quarter about its middle and back; mirrored it stays in its box. Text among others is refused.
        ClearSingleContentSelection();
        await BeginContentGestureAsync(_slots[0], 0, new AnnotationPoint(130, 640), null!);
        await CompleteContentImageDragAsync(new AnnotationPoint(130, 640));
        await Task.Delay(200);
        if (_transformRow.Visibility != Visibility.Visible) throw new Exception("An image does not offer to be mirrored.");
        await Press(19, "Rotated.");
        var turned = (await PageSnapshotAsync()).Logo;
        if (Math.Abs(turned.Width - original.Logo.Height) > 0.05 || Math.Abs(turned.X + turned.Width / 2 - original.Logo.X - original.Logo.Width / 2) > 0.05 || _selectedContentImage?.Bounds != turned)
            throw new Exception($"The turned logo is at {turned}, selected {_selectedContentImage?.Bounds}");
        await Press(18, "Rotated.");
        await Press(16, "Mirrored horizontally.");
        RequireShifted(original, await PageSnapshotAsync(), dx: 0, dy: 0, footerMoves: false, "after turning back and mirroring");
        if (!_pendingImageEdits.Contains((0, _selectedContentImage!.Id))) throw new Exception("A turned image is offered to be replaced before it is saved.");
        for (var step = 0; step < 3; step++)
        {
            if (!UndoButton.IsEnabled) throw new Exception($"Only {step} of three changes were recorded.");
            await ApplyHistoryAsync(true);
        }
        if (UndoButton.IsEnabled) throw new Exception("Each turn must be one undo step.");
        // The logo and the frame beside it, as one: where the logo lands tells left from right and over from across.
        var (left, bottom) = (Math.Min(original.Logo.X, original.Frame.X), Math.Min(original.Logo.Y, original.Frame.Y));
        var middleX = (left + Math.Max(original.Logo.X + original.Logo.Width, original.Frame.X + original.Frame.Width)) / 2;
        var middleY = (bottom + Math.Max(original.Logo.Y + original.Logo.Height, original.Frame.Y + original.Frame.Height)) / 2;
        var (awayX, awayY) = (original.Logo.X + original.Logo.Width / 2 - middleX, original.Logo.Y + original.Logo.Height / 2 - middleY);
        if (Math.Abs(awayX) < 1) throw new Exception("The logo is not to one side of the middle, so nothing would tell the four apart.");
        foreach (var (button, status, x, y) in new[]
        {
            (16, "Mirrored horizontally.", -awayX, awayY), (17, "Mirrored vertically.", awayX, -awayY),
            (18, "Rotated.", -awayY, awayX), (19, "Rotated.", awayY, -awayX),
        })
        {
            ClearSingleContentSelection();
            // The undo before has the page read again.
            for (var attempt = 0; _pageContent[0].Content is null && attempt < 100; attempt++) await Task.Delay(50);
            var read = _pageContent[0].Content ?? throw new Exception("The page was not read again after an undo.");
            SelectContent(ContentSelection.Empty(0).Toggle(read.Images[0]).Toggle(read.Paths[0]), several: true);
            await Press(button, status);
            var turnedLogo = (await PageSnapshotAsync()).Logo;
            if (Math.Abs(turnedLogo.X + turnedLogo.Width / 2 - middleX - x) > 0.05 || Math.Abs(turnedLogo.Y + turnedLogo.Height / 2 - middleY - y) > 0.05)
                throw new Exception($"Button {button} took the logo to {turnedLogo}, not ({x}, {y}) from ({middleX}, {middleY}).");
            await ApplyHistoryAsync(true);
            if (UndoButton.IsEnabled) throw new Exception($"Button {button} was more than one undo step.");
        }
        await TypedAngleSmokeAsync(original);
        await TurnHandleSmokeAsync(original);
        await MarqueeAsync(new AnnotationPoint(60, 787), new AnnotationPoint(520, 590));
        await Press(17, "Text cannot be mirrored. Select only images and shapes.");
        RequireSelection("after a refused mirror", blocks: 2, images: 1, paths: 1);
        // Two texts, the logo and the frame: the logo sets the left edge.
        await MarqueeAsync(new AnnotationPoint(60, 787), new AnnotationPoint(520, 590));
        await Press(2, "Selection aligned.");
        if (_alignRow.Visibility != Visibility.Visible) throw new Exception("Several items cannot be aligned.");
        RequireSelection("after aligning", blocks: 2, images: 1, paths: 1);
        await Press(15, "Sent to back.");
        RequireSelection("after sending to the back", blocks: 2, images: 1, paths: 1);
        await ApplyHistoryAsync(true);
        await MarqueeAsync(new AnnotationPoint(60, 787), new AnnotationPoint(520, 590));
        var now = await PageSnapshotAsync();
        if (new[] { now.Cliente, now.Domingo, now.Logo, now.Frame }.Any(box => Math.Abs(box.X - original.Logo.X) > 0.05) || Math.Abs(now.Cliente.Y - original.Cliente.Y) > 0.05 || now.Footer != original.Footer)
            throw new Exception($"Aligned to the left, the page reads {now}");
        await Press(2, "The selection is already aligned that way.");
        await ApplyHistoryAsync(true);
        RequireShifted(original, await PageSnapshotAsync(), dx: 0, dy: 0, footerMoves: false, "after undoing the alignment");

        // Spaced across, so the two lines stay two blocks; then the logo made as wide as the frame.
        await MarqueeAsync(new AnnotationPoint(60, 787), new AnnotationPoint(520, 590));
        await Press(8, "Selection distributed.");
        now = await PageSnapshotAsync();
        var across = new[] { now.Cliente, now.Domingo, now.Logo, now.Frame }.OrderBy(box => box.X).ToArray();
        var gaps = across.Zip(across.Skip(1), (left, right) => right.X - (left.X + left.Width)).ToArray();
        if (gaps.Any(gap => Math.Abs(gap - gaps[0]) > 0.05)) throw new Exception($"The spaced gaps are {string.Join("; ", gaps)}");
        await Press(8, "The selection is already evenly spaced that way.");
        await Press(10, "Sizes matched.");
        var wide = await PageSnapshotAsync();
        if (Math.Abs(wide.Logo.Width - original.Frame.Width) > 0.05 || Math.Abs(wide.Logo.X - now.Logo.X) > 0.05 || Math.Abs(wide.Logo.Height - now.Logo.Height) > 0.05 || wide.Cliente != now.Cliente)
            throw new Exception($"With one width, the page reads {wide}");
        await Press(10, "The images and shapes already have that size.");
        for (var step = 0; step < 5 && UndoButton.IsEnabled; step++) await ApplyHistoryAsync(true);
        RequireShifted(original, await PageSnapshotAsync(), dx: 0, dy: 0, footerMoves: false, "after undoing the spacing and the size");
    }

    private async Task PressArrangeAsync(int button, string status)
    {
        await Task.Delay(200);
        if (!_arrangeButtons[button].IsEnabled) throw new Exception($"Arrange button {button} is not offered.");
        AnnotationStatus.Text = "";
        new Microsoft.UI.Xaml.Automation.Peers.ButtonAutomationPeer(_arrangeButtons[button]).Invoke();
        for (var attempt = 0; attempt < 2 || ((AnnotationStatus.Text != status || (_isBusy && status != "")) && attempt < 60); attempt++) await Task.Delay(50);
        if (AnnotationStatus.Text != status) throw new Exception($"Arrange button {button} says {AnnotationStatus.Text}, not {status}");
    }

    /// <summary>A group: every way to pick takes all of it, a drag moves it, undo leaves it, and Ungroup lets go. None of it is an edit.</summary>
    private async Task GroupSmokeAsync(PageSnapshot original)
    {
        const int group = 20, ungroup = 21;
        AnnotationPoint onText = new(312, 653), onLogo = new(130, 640);
        async Task ShiftPress(AnnotationPoint at)
        {
            _contentPressShift = true;
            await BeginContentGestureAsync(_slots[0], 0, at, null!);
            _contentPressShift = false;
        }
        await OpenSelectionSmokeAsync(TablePdf());
        SetContentEditMode(true);
        await BeginContentGestureAsync(_slots[0], 0, onLogo, null!);
        await CompleteContentImageDragAsync(onLogo);
        await Task.Delay(200);
        if (_arrangeButtons[group].IsEnabled || _groupReason!.Text != "Grouping needs two or more items on one page.") throw new Exception($"One image may be grouped: {_groupReason!.Text}");

        await MarqueeAsync(EmptyAboveTable, new AnnotationPoint(520, 590));
        await PressArrangeAsync(group, "Grouped 3 items. Groups last while the document is open.");
        RequireSelection("after grouping", blocks: 2, images: 0, paths: 1);
        if (_annotationState!.CanUndo) throw new Exception("Grouping recorded a step.");
        await Task.Delay(200);
        if (_arrangeButtons[group].IsEnabled || _groupReason.Text != "These items are already one group.") throw new Exception("One group may be grouped again.");
        if (_arrangeButtons[2].IsEnabled || ((Microsoft.UI.Xaml.Controls.TextBlock)_alignRow!.Children[2]).Text != "Aligning needs two or more items. A group counts as one.") throw new Exception("A lone group may be aligned.");

        ClearContentSelection();
        SelectGroupAt(_slots[0], 0, onLogo);
        if (_contentSelection is not null) throw new Exception("A right click on the loose logo selected a group.");
        SelectGroupAt(_slots[0], 0, onText);
        RequireSelection("after a right click on the text", blocks: 2, images: 0, paths: 1);
        if (GroupEntries() is not [{ Enabled: false, Reason: not null }, { Enabled: true, Reason: null }]) throw new Exception("The menu does not offer to ungroup, and only that.");

        await OpenContentEditorOnDoubleTapAsync(0, onText);
        if (_pump.Box?.Box.Text != "Cliente") throw new Exception($"A double click on a grouped text opens {_pump.Box?.Box.Text ?? "nothing"}. Status: {AnnotationStatus.Text}");
        CancelContentEditor();

        ClearContentSelection();
        await DragSelectionAsync(onText, new AnnotationPoint(onText.X + 20, onText.Y - 200));
        RequireSelection("after dragging one item of the group", blocks: 2, images: 0, paths: 1);
        var moved = await PageSnapshotAsync();
        RequireShifted(original with { Logo = moved.Logo }, moved with { Logo = new(moved.Logo.X + 20, moved.Logo.Y - 200, moved.Logo.Width, moved.Logo.Height) }, dx: 20, dy: -200, footerMoves: false, "after dragging the group");
        if (moved.Logo != original.Logo) throw new Exception($"The logo went with the group, to {moved.Logo}.");
        await ApplyHistoryAsync(true);
        RequireShifted(original, await PageSnapshotAsync(), dx: 0, dy: 0, footerMoves: false, "after undoing the group's move");
        if (UndoButton.IsEnabled) throw new Exception("Moving a group was more than one undo step.");

        await ShiftPress(onLogo);
        await ShiftPress(onText);
        RequireSelection("after SHIFT+click on the logo and the group", blocks: 2, images: 1, paths: 1);
        await ShiftPress(new AnnotationPoint(300, 640));
        RequireSelection("after SHIFT+click on the group's frame", blocks: 0, images: 1, paths: 0);
        // Only the frame's right side is under it.
        await MarqueeAsync(new AnnotationPoint(520, 700), new AnnotationPoint(495, 590));
        RequireSelection("after a marquee over one side of the group", blocks: 2, images: 0, paths: 1);

        // Left with the logo: the group goes there as it is, in one step.
        await ShiftPress(onLogo);
        await PressArrangeAsync(2, "Selection aligned.");
        RequireSelection("after aligning the group", blocks: 2, images: 1, paths: 1);
        moved = await PageSnapshotAsync();
        var by = original.Logo.X - original.Frame.X;
        RequireShifted(original with { Logo = moved.Logo }, moved with { Logo = moved.Logo with { X = moved.Logo.X + by } }, dx: by, dy: 0, footerMoves: false, "after aligning the group");
        if (moved.Logo != original.Logo) throw new Exception($"The logo set the edge and went to {moved.Logo}.");
        await ApplyHistoryAsync(true);
        if (UndoButton.IsEnabled) throw new Exception("Aligning a group was more than one undo step.");

        await MarqueeAsync(new AnnotationPoint(520, 700), new AnnotationPoint(495, 590));
        await PressArrangeAsync(ungroup, "Ungrouped.");
        ClearContentSelection();
        _contentPointerDown = true;
        await BeginContentGestureAsync(_slots[0], 0, onText, null!);
        _contentPointerDown = false;
        await CompleteTextBlockGestureAsync(onText, dragging: false);
        if (_contentSelection is not null || _selectedTextBlock?.Text != "Cliente") throw new Exception($"Ungrouped, a click on the text selects {_contentSelection?.Count} items.");
        if (_annotationState.CanUndo) throw new Exception("Ungrouping recorded a step.");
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

    /// <summary>A client box — a stroked frame with two lines inside — a logo to its left, drawn by <paramref name="logo"/>, and a footer.</summary>
    private static byte[] TablePdf(string logo = "/Im1 Do")
    {
        var content = "0.5 w 300 600 200 80 re S "
            // 30pt apart, past the 2.4 em a paragraph allows: two blocks, not one.
            + "BT /F1 12 Tf 310 650 Td (Cliente) Tj 0 -30 Td (Domingo) Tj ET "
            + $"q 60 0 0 40 100 620 cm {logo} Q "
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
