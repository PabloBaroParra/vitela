using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The rotation handle (GTK #950): a round grip outside the top edge of the
/// selected images and shapes, dragged round to turn them. A drag only turns
/// outlines; the release records what it came to as the typed angle does,
/// which is also the keyboard's way.
/// </summary>
public sealed partial class MainWindow
{
    /// <param name="Of">What was selected when it began: once something else is, the drag is over.</param>
    /// <param name="From">The angle one image was at. Nothing else has one.</param>
    /// <param name="Moved">Whether the pointer has gone further than a click's.</param>
    /// <param name="Turn">How far the selection is turned, in degrees clockwise as drawn.</param>
    /// <param name="Steps">Whether that was to a step, with SHIFT held.</param>
    private sealed record TurnDrag(string SessionId, uint PageIndex, object Of, AnnotationRect Bounds, AnnotationPoint Origin,
        AnnotationPoint Current, double? From, bool Moved, double Turn, bool Steps)
    {
        public AnnotationPoint Centre => new(Bounds.X + Bounds.Width / 2, Bounds.Y + Bounds.Height / 2);
    }

    private TurnDrag? _turnDrag;
    /// <summary>The pointer rests on the handle: a press is its, whatever lies under it.</summary>
    private bool _overTurnHandle;
    private readonly TextBlock _turnReading = new() { Foreground = new SolidColorBrush(Microsoft.UI.Colors.White), FontSize = 12 };
    private Border? _turnLabel;

    /// <summary>What can be turned, by the object that stands for it, and its box. Text cannot.</summary>
    private (object Of, uint PageIndex, AnnotationRect Bounds, double? Angle)? Turnable()
    {
        if (!_contentEditMode || _session is null || ContentEditorOpen || _contentInsertKind is not null
            // Busy, the button is off for a moment: the handle stays, and the press is refused before it gets here.
            || !(ContentEditButton.IsEnabled || _isBusy)
            || ClipboardSelection() is not { Blocks.Count: 0 } selection || QuickActionsSelected() is not { } selected) return null;
        object of = _contentSelection ?? (object?)_selectedContentImage ?? _selectedContentPath!;
        return selected.PageIndex < _slots.Count && selected.PageIndex < _session.Pages.Count
            ? (of, selected.PageIndex, selected.Bounds, selection.LoneImage?.Turn?.Degrees) : null;
    }

    private TurnHandlePlace PlaceTurnHandle(PageSlot slot, uint pageIndex, AnnotationRect bounds)
    {
        var page = PlacementOf(slot, (int)pageIndex);
        return TurnHandle.Place(_facade.PlaceRect(bounds, page), page.WidthPt * page.Scale, page.HeightPt * page.Scale);
    }

    private bool IsOnTurnHandle(PageSlot slot, uint pageIndex, AnnotationPoint point)
    {
        if (Turnable() is not { } turnable || turnable.PageIndex != pageIndex) return false;
        var at = PlaceTurnHandle(slot, pageIndex, turnable.Bounds).At;
        var pointer = PlaceOnPage(slot, (int)pageIndex, point);
        return Math.Abs(pointer.Left - at.Left) <= HandleReachPx && Math.Abs(pointer.Top - at.Top) <= HandleReachPx;
    }

    /// <summary>Claims a press on the handle. The corner handles were asked first, where the two overlap.</summary>
    private bool BeginTurn(PageSlot slot, uint pageIndex, string sessionId, AnnotationPoint point, PointerRoutedEventArgs? args)
    {
        if (!IsOnTurnHandle(slot, pageIndex, point) || Turnable() is not { } turnable) return false;
        // Released before the page content arrived: a click, which does nothing here.
        if (!_contentPointerDown && args is not null) return true;
        _turnDrag = new(sessionId, pageIndex, turnable.Of, turnable.Bounds, point, point, turnable.Angle, Moved: false, Turn: 0, Steps: false);
        ClaimPageFocus();
        if (args is not null) slot.Annotations.CapturePointer(args.Pointer);
        return true;
    }

    private void ContinueTurn(int pageIndex, AnnotationPoint point, bool steps)
    {
        if (_turnDrag is not { } drag || drag.PageIndex != pageIndex) return;
        var moved = drag.Moved || Travelled(drag.PageIndex, drag.Origin, point);
        // On the very centre there is no telling: it stays as it was.
        var turned = moved ? TurnHandle.Turned(drag.Centre, drag.Origin, point) : null;
        _turnDrag = drag with { Current = point, Moved = moved, Turn = turned is { } by ? TurnHandle.Settled(drag.From ?? 0, by, steps) : drag.Turn, Steps = steps };
        DrawContentOutlines(drag.PageIndex);
    }

    private async Task EndTurnAsync(PageSlot slot, int pageIndex, PointerRoutedEventArgs args)
    {
        if (_turnDrag is not { } drag || drag.PageIndex != pageIndex) return;
        // SHIFT let go just before the button has not been drawn: what was is recorded.
        ContinueTurn(pageIndex, ToPdf(slot, pageIndex, args.GetCurrentPoint(slot.Annotations).Position), drag.Moved ? drag.Steps : HeldShift(args));
        var completed = CompleteTurnAsync();
        slot.Annotations.ReleasePointerCapture(args.Pointer);
        await completed;
    }

    /// <summary>Lets go of the handle where it is. The drag is over before anything is awaited, as releasing the capture cancels one.</summary>
    private async Task CompleteTurnAsync()
    {
        if (_turnDrag is not { } drag) return;
        var current = IsCurrentTurn(drag);
        _turnDrag = null;
        DrawContentOutlines(drag.PageIndex);
        if (current && drag.Turn != 0 && QuickChangesAllowed) await TransformSelectionAsync(new(ContentTransformKind.Turn, drag.Turn));
    }

    private void CancelTurn(int pageIndex)
    {
        if (_turnDrag?.PageIndex != pageIndex) return;
        _turnDrag = null;
        DrawContentOutlines((uint)pageIndex);
    }

    private bool IsCurrentTurn(TurnDrag drag) =>
        _session?.SessionId == drag.SessionId && Turnable() is { } turnable && ReferenceEquals(turnable.Of, drag.Of) && turnable.Bounds == drag.Bounds;

    private static bool HeldShift(PointerRoutedEventArgs args) => args.KeyModifiers.HasFlag(global::Windows.System.VirtualKeyModifiers.Shift);

    /// <summary>Whether the selection on a page is drawn turned, and so not where it lies.</summary>
    private bool IsTurning(uint pageIndex) => _turnDrag is { Moved: true } drag && drag.PageIndex == pageIndex && IsCurrentTurn(drag);

    /// <summary>How far the handle goes over the selection's box and how far under it: what the bar beside it leaves free.</summary>
    private (double Over, double Under) TurnHandleClearance(PageSlot slot, uint pageIndex, PlacedRect box)
    {
        if (Turnable() is not { } turnable || turnable.PageIndex != pageIndex) return (0, 0);
        var at = PlaceTurnHandle(slot, pageIndex, turnable.Bounds).At.Top;
        return (Math.Max(0, box.Top - (at - TurnHandle.RadiusPx)), Math.Max(0, at + TurnHandle.RadiusPx - (box.Top + box.Height)));
    }

    /// <summary>Draws the handle; while it is dragged, each selected box turned as far as it is, the handle with it, and the angle by the pointer.</summary>
    private void DrawTurnHandle(PageSlot slot, uint pageIndex)
    {
        if (_turnLabel?.Parent is Panel shown && (ReferenceEquals(shown, slot.Content) || _turnDrag is null)) shown.Children.Remove(_turnLabel);
        var drag = _turnDrag is { } held && held.PageIndex == pageIndex && IsCurrentTurn(held) ? held : null;
        if ((drag is null && ContentDragging) || Turnable() is not { } turnable || turnable.PageIndex != pageIndex) return;
        var turn = drag?.Turn ?? 0;
        var centre = PlaceOnPage(slot, (int)pageIndex, new(turnable.Bounds.X + turnable.Bounds.Width / 2, turnable.Bounds.Y + turnable.Bounds.Height / 2));
        if (drag is { Moved: true } && ClipboardSelection() is { } selection)
        {
            foreach (var box in selection.Boxes)
            {
                var outline = new Rectangle { Stroke = HandleBrush, StrokeThickness = 2 };
                PlaceOverPage(outline, slot, (int)pageIndex, box, minSide: 2);
                Turned(outline);
            }
        }
        var handle = PlaceTurnHandle(slot, pageIndex, turnable.Bounds);
        var (top, bottom) = (Math.Min(handle.At.Top, handle.Foot.Top), Math.Max(handle.At.Top, handle.Foot.Top));
        Turned(At(new Rectangle { Width = 1, Height = bottom - top, Fill = HandleBrush }, handle.Foot.Left - 0.5, top));
        const double side = 2 * TurnHandle.RadiusPx;
        // The white round it makes it stand out on a dark picture.
        Turned(At(new Rectangle
        {
            Width = side, Height = side, RadiusX = side / 2, RadiusY = side / 2,
            Fill = HandleBrush, Stroke = new SolidColorBrush(Microsoft.UI.Colors.White), StrokeThickness = 1.5,
        }, handle.At.Left - side / 2, handle.At.Top - side / 2));
        if (drag is not { Moved: true }) return;

        _turnReading.Text = AngleField.Shown((drag.From ?? 0) + turn, comma: I18n.Active == Language.Spanish) + "°";
        _turnLabel ??= new Border { Background = HandleBrush, CornerRadius = new CornerRadius(3), Padding = new Thickness(5, 1, 5, 2), IsHitTestVisible = false, Child = _turnReading };
        _turnLabel.Measure(new global::Windows.Foundation.Size(double.PositiveInfinity, double.PositiveInfinity));
        var (pointer, page) = (PlaceOnPage(slot, (int)pageIndex, drag.Current), PlacementOf(slot, (int)pageIndex));
        double Beside(double at, double size, double end) => Math.Max(0, Math.Min(at + 14, end - size));
        Canvas.SetLeft(_turnLabel, Beside(pointer.Left, _turnLabel.DesiredSize.Width, page.WidthPt * page.Scale));
        Canvas.SetTop(_turnLabel, Beside(pointer.Top, _turnLabel.DesiredSize.Height, page.HeightPt * page.Scale));
        slot.Content.Children.Add(_turnLabel);

        static Rectangle At(Rectangle shape, double left, double top)
        {
            Canvas.SetLeft(shape, left);
            Canvas.SetTop(shape, top);
            return shape;
        }

        void Turned(Rectangle shape)
        {
            shape.IsHitTestVisible = false;
            if (turn != 0) shape.RenderTransform = new RotateTransform { Angle = turn, CenterX = centre.Left - Canvas.GetLeft(shape), CenterY = centre.Top - Canvas.GetTop(shape) };
            slot.Content.Children.Add(shape);
        }
    }
}
