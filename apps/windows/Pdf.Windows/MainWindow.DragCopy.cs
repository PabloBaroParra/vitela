using Microsoft.UI.Xaml.Input;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;

namespace Pdf.Windows;

/// <summary>
/// Ctrl+drag of page content or an annotation (GTK #934): the original stays
/// and a copy lands where the drag ends, recorded as Ctrl+D records one. Only
/// a move is copied: a corner drag stays a resize.
/// </summary>
public sealed partial class MainWindow
{
    /// <summary>
    /// Whether Ctrl is held, as the last pointer move or release said: pressing
    /// or letting go of it in mid-drag switches between a copy and a move.
    /// </summary>
    private bool _dragCopies;

    private void TrackDragCopy(PointerRoutedEventArgs args) =>
        _dragCopies = (args.KeyModifiers & global::Windows.System.VirtualKeyModifiers.Control) != 0;

    /// <summary>
    /// Ends a move of <paramref name="selection"/> as a copy; false, doing
    /// nothing, when Ctrl is up and it is a plain move. A Ctrl+click whose
    /// pointer barely moved stays the click it was.
    /// </summary>
    private async Task<bool> DropContentCopyAsync(ContentSelection selection, AnnotationPoint from, AnnotationPoint to)
    {
        if (!_dragCopies) return false;
        if (Travelled(selection.PageIndex, from, to)) await DuplicateContentAsync(selection, _ => (to.X - from.X, to.Y - from.Y));
        return true;
    }

    /// <summary>Ends an annotation's move, or drops its copy while Ctrl is held.</summary>
    private async Task DropAnnotationAsync(Annotation annotation, PointerDrag completed)
    {
        var (dx, dy) = (completed.Current.X - completed.Origin.X, completed.Current.Y - completed.Origin.Y);
        if (!CopiesAnnotation(completed))
        {
            if (dx != 0 || dy != 0) await ApplyEditAsync(new PdfCoreEdit.Move(annotation.Id, dx, dy));
        }
        else if (Travelled((uint)completed.PageIndex, completed.Origin, completed.Current)) await DuplicateAnnotationAsync(annotation, dx, dy);
    }

    private bool CopiesAnnotation(PointerDrag drag) => _dragCopies && drag is { Tool: null, HandleCorner: null };

    private bool Travelled(uint page, AnnotationPoint from, AnnotationPoint to) =>
        page < _slots.Count && Math.Max(Math.Abs(to.X - from.X), Math.Abs(to.Y - from.Y)) * _slots[(int)page].Scale > TextDragThresholdPx;

    /// <summary>What a drag in flight on a page would copy, where it still is: outlined while the copy moves.</summary>
    private AnnotationRect? CopiedOriginal(uint pageIndex)
    {
        if (!_dragCopies) return null;
        if (_contentImageDrag is { Corner: null } image && image.Image.PageIndex == pageIndex) return image.Image.Bounds;
        if (_contentPathDrag is { Corner: null } path && path.Path.PageIndex == pageIndex) return path.Path.Bounds;
        if (_textBlockDrag is { Dragging: true } text && text.Block.PageIndex == pageIndex) return DrawnBounds(text.Block);
        return _selectionGesture is { Kind: SelectionGestureKind.Drag, Dragging: true } several && several.PageIndex == pageIndex
            ? _contentSelection?.Bounds(DrawnBounds) : null;
    }

    private void DrawCopiedOriginal(PageSlot slot, uint pageIndex)
    {
        if (CopiedOriginal(pageIndex) is not { } bounds) return;
        var outline = RestingOutline();
        PlaceOverPage(outline, slot, (int)pageIndex, bounds, minSide: 2);
        slot.Content.Children.Add(outline);
    }

    /// <summary>Escape while something on the page is dragged, copy or move: nothing is recorded. False when nothing is.</summary>
    private bool CancelObjectDrag()
    {
        var page = _pointerDrag is { Tool: null } annotation ? (uint)annotation.PageIndex : _turnDrag?.PageIndex ?? _contentImageDrag?.Image.PageIndex ?? _contentPathDrag?.Path.PageIndex ?? _textBlockDrag?.Block.PageIndex
            ?? (_selectionGesture is { Kind: SelectionGestureKind.Drag } gesture ? gesture.PageIndex : null);
        if (page is not { } index) return false;
        CancelPagePointerGesture((int)index);
        if (index < _slots.Count) _slots[(int)index].Annotations.ReleasePointerCaptures();
        AnnotationStatus.Text = I18n.T("drag-cancelled");
        return true;
    }
}
