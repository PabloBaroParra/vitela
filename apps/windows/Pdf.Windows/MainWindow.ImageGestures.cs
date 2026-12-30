using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>Canvas selection and geometry gestures for page-content images.</summary>
public sealed partial class MainWindow
{
    private sealed record ContentImageDrag(string SessionId, ContentImage Image, AnnotationPoint Origin,
        AnnotationPoint Current, Corner? Corner);

    private ContentImage? _selectedContentImage;
    private ContentImageDrag? _contentImageDrag;
    private readonly HashSet<(uint Page, ulong Image)> _pendingImageEdits = [];

    private async Task BeginContentGestureAsync(PageSlot slot, int pageIndex, AnnotationPoint point,
        Microsoft.UI.Xaml.Input.PointerRoutedEventArgs args)
    {
        // What the press was aimed at, before the awaits below let the
        // pointer move the hover elsewhere (MainWindow.ContentHover.cs).
        _contentPressHover = _contentHover;
        if (_session is null || !_contentEditMode || !ContentEditButton.IsEnabled || _isBusy || _dialogOpen)
        {
            return;
        }

        var sessionId = _session.SessionId;
        await CommitContentEditorAsync();
        if (_session?.SessionId != sessionId || !_contentEditMode || !ContentEditButton.IsEnabled || _isBusy || _dialogOpen
            || InlineEditStillOpen())
        {
            return;
        }

        var content = await EnsurePageContentAsync((uint)pageIndex);
        if (_session?.SessionId != sessionId || !_contentEditMode || content is null)
        {
            return;
        }

        // SHIFT+click, a drag inside a multi-selection, or a marquee from
        // empty page (B25 T-208); anything else is a single-item gesture.
        if (BeginContentSelectionGesture(slot, pageIndex, sessionId, content, point, args))
        {
            return;
        }

        var selected = _selectedContentImage is { PageIndex: var selectedPage } current && selectedPage == pageIndex
            ? current : null;
        var corner = selected is not null ? CornerAt(selected.Bounds, point, HandleReachPx / slot.Scale) : null;
        var hit = selected is not null && (corner is not null || Contains(selected.Bounds, point))
            ? selected
            : content.Images.LastOrDefault(image => Contains(image.Bounds, point));
        // A press anywhere but on text lets go of the selected text block.
        if (hit is not null || !content.TextRuns.Any(run => Contains(BoundsOf(run), point)))
        {
            ClearTextBlockSelection();
        }
        if (hit is null)
        {
            if (_selectedContentImage is not null)
            {
                _selectedContentImage = null;
                RedrawContentImageSelection();
            }
            // Text outranks a path: a table's frame encloses its own cells,
            // and an armed insert means "put something here", not "select".
            var onText = content.TextRuns.Any(run => Contains(BoundsOf(run), point));
            if (_contentInsertKind is null && !onText && BeginContentPathGesture(slot, sessionId, content, point, args))
            {
                return;
            }
            if (_selectedContentPath is not null)
            {
                ClearContentPathSelection();
                RedrawContentPathSelection();
            }
            // An armed insert kind turns a miss into new content; an image
            // under the pointer still wins, exactly as with nothing armed.
            if (_contentInsertKind is { } insert)
            {
                await InsertContentAtAsync(insert, (uint)pageIndex, point);
                return;
            }
            // A press on text is a click or a block drag; which one is decided
            // by how far the pointer goes before it lets go.
            if (await BeginTextBlockGestureAsync(slot, pageIndex, sessionId, content, point, args))
            {
                return;
            }
            await OpenContentEditorAsync((uint)pageIndex, point);
            return;
        }

        // With an insert armed, no selection gesture was asked above.
        if (_contentInsertKind is not null && BeginGroupPress(slot, sessionId, content, point, args, ContentHoverMember.Of(hit))) return;
        ClearContentPathSelection();
        _selectedContentImage = hit;
        ClaimPageFocus();
        // An image moved or resized before a save can be dragged again: the
        // core folds the new box into the queued edit, which keeps the
        // snapshot the file holds. Only Replace still waits for a save.
        _contentImageDrag = new(sessionId, hit, point, point, ReferenceEquals(hit, selected) ? corner : null);
        // No pointer in the smoke harness, which drives the gesture by points.
        if (args is not null) slot.Annotations.CapturePointer(args.Pointer);
        RedrawContentImageSelection();
    }

    private void ContinueContentImageGesture(int pageIndex, AnnotationPoint point)
    {
        if (_contentImageDrag is { Image.PageIndex: var dragPage } drag && dragPage == pageIndex)
        {
            _contentImageDrag = drag with { Current = point };
            RedrawContentImageSelection();
        }
    }

    private async Task EndContentImageGestureAsync(PageSlot slot, int pageIndex, Microsoft.UI.Xaml.Input.PointerRoutedEventArgs args)
    {
        if (_contentImageDrag is not { Image.PageIndex: var dragPage } drag || dragPage != pageIndex)
        {
            return;
        }

        var completed = drag with { Current = ToPdf(slot, pageIndex, args.GetCurrentPoint(slot.Annotations).Position) };
        _contentImageDrag = null;
        slot.Annotations.ReleasePointerCapture(args.Pointer);
        await RecordContentImageDragAsync(completed);
    }

    /// <summary>Records the drag in progress as ending at <paramref name="point"/> — the smoke harness's release.</summary>
    private async Task CompleteContentImageDragAsync(AnnotationPoint point)
    {
        if (_contentImageDrag is not { } drag) return;
        _contentImageDrag = null;
        await RecordContentImageDragAsync(drag with { Current = point });
    }

    private async Task RecordContentImageDragAsync(ContentImageDrag completed)
    {
        var before = completed.Image.Bounds;
        var after = ImageDragRect(completed);
        if (before == after)
        {
            RedrawContentImageSelection();
            return;
        }

        if (_session?.SessionId != completed.SessionId || !_contentEditMode || !ContentEditButton.IsEnabled || _dialogOpen
            || !ReferenceEquals(_selectedContentImage, completed.Image))
        {
            RedrawContentImageSelection();
            return;
        }
        if (completed.Corner is null && await DropContentCopyAsync(ContentSelection.Empty(completed.Image.PageIndex).Toggle(completed.Image), completed.Origin, completed.Current))
        {
            RedrawContentImageSelection();
            return;
        }
        await RecordImageBoundsAsync(completed.SessionId, completed.Image, after, completed.Corner is not null);
    }

    /// <summary>Records <paramref name="edited"/> at a new box, dragged or typed there. False when it stayed.</summary>
    private async Task<bool> RecordImageBoundsAsync(string sessionId, ContentImage edited, AnnotationRect after, bool resize)
    {
        SetBusy(true);
        try
        {
            // The handle may predate an edit on another page; see CurrentContentImageAsync.
            if (await CurrentContentImageAsync(sessionId, edited) is not { } current)
            {
                return false;
            }
            var result = await _facade.SetImageBoundsAsync(sessionId, current, after);
            if (_session?.SessionId != sessionId)
            {
                return false;
            }

            // The facade records exactly one ResizeImage command for bounds
            // changes, including a corner drag that moved the origin.
            _contentEditedPages.Add(edited.PageIndex);
            AfterImageEdit(edited.PageIndex);
            if (!result.IsSuccess)
            {
                await RefreshAnnotationStateAsync();
                AnnotationStatus.Text = result.Error!.Message;
                return false;
            }

            _pendingImageEdits.Add((edited.PageIndex, edited.Id));
            _annotationState = result.Value;
            UpdateAnnotationControls(_annotationState);
            AnnotationStatus.Text = !resize ? I18n.T("edit-image-moved-save")
                : I18n.T("edit-image-resized-save");
            // The selection frame follows the image: re-read the page and
            // select the same image where it now is, so the next drag starts
            // from what is painted.
            if (await EnsurePageContentAsync(edited.PageIndex) is { } content
                && ReferenceEquals(_selectedContentImage, edited))
            {
                _selectedContentImage = content.Images.FirstOrDefault(image => image.Id == edited.Id);
            }
            return true;
        }
        finally
        {
            SetBusy(false);
            RedrawContentImageSelection();
        }
    }

    /// <summary>Where the drag has the image. A click has it where it was, though a handle takes one some way off its corner.</summary>
    private static AnnotationRect ImageDragRect(ContentImageDrag drag) => drag.Current == drag.Origin ? drag.Image.Bounds
        : drag.Corner is { } corner
        ? drag.Image.Oblique ? BoxFrame.PulledInProportion(drag.Image.Bounds, CornerPoint(drag.Image.Bounds, Opposite(corner)), drag.Current)
            : ResizedRect(drag.Image.Bounds, corner, drag.Current)
        : MovedRect(drag.Image.Bounds, drag.Origin, drag.Current);

    private void CancelContentImageGesture(int pageIndex)
    {
        if (_contentImageDrag?.Image.PageIndex == pageIndex)
        {
            _contentImageDrag = null;
            RedrawContentImageSelection();
        }
    }

    private void ResetContentImageGestureState()
    {
        ClearContentImageSelection();
        ClearContentPathSelection();
        _pendingImageEdits.Clear();
    }

    private void ClearContentImageSelection()
    {
        _selectedContentImage = null;
        _contentImageDrag = null;
    }

    private void RedrawContentImageSelection()
    {
        UpdateImageCard();
        foreach (var index in Enumerable.Range(0, _slots.Count))
        {
            DrawContentOutlines((uint)index);
        }
    }

    /// <summary>The resting grey dashes round every image but the selected one, which draws its own frame.</summary>
    private void DrawRestingImageOutlines(PageSlot slot, uint pageIndex, PageContent content)
    {
        foreach (var image in content.Images)
        {
            if (_selectedContentImage is { } selected && selected.PageIndex == pageIndex && selected.Id == image.Id) continue;
            var outline = RestingOutline();
            PlaceOverPage(outline, slot, (int)pageIndex, image.Bounds, minSide: 2);
            slot.Content.Children.Add(outline);
        }
    }

    private void DrawContentImageSelection(PageSlot slot, uint pageIndex)
    {
        if (_selectedContentImage is not { } image || image.PageIndex != pageIndex || IsTurning(pageIndex))
        {
            return;
        }

        var bounds = _contentImageDrag is { Image.Id: var id } drag && id == image.Id
            ? ImageDragRect(drag)
            : image.Bounds;
        var outline = new Rectangle
        {
            Stroke = HandleBrush,
            StrokeThickness = 2,
            IsHitTestVisible = false,
        };
        PlaceOverPage(outline, slot, (int)pageIndex, bounds, minSide: 2);
        slot.Content.Children.Add(outline);
        DrawContentImageHandles(slot, pageIndex, bounds);
    }

    private void DrawContentImageHandles(PageSlot slot, uint pageIndex, AnnotationRect bounds)
    {
        foreach (var corner in AllCorners)
        {
            var point = PlaceOnPage(slot, (int)pageIndex, CornerPoint(bounds, corner));
            var handle = new Rectangle { Width = HandleReachPx, Height = HandleReachPx, Fill = HandleBrush, IsHitTestVisible = false };
            Microsoft.UI.Xaml.Controls.Canvas.SetLeft(handle, point.Left - HandleReachPx / 2);
            Microsoft.UI.Xaml.Controls.Canvas.SetTop(handle, point.Top - HandleReachPx / 2);
            slot.Content.Children.Add(handle);
        }
    }
}
