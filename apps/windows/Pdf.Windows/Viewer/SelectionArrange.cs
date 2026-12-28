using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>The six ways to line items up, named as the reader sees the page.</summary>
public enum AlignEdge { Left, Center, Right, Top, Middle, Bottom }

/// <summary>
/// Where aligning, centering, spacing evenly and matching sizes put a
/// selection (GTK #887, #889, #892, #894). Edges are
/// the ones the reader sees, on a turned page too, and an item moves along one
/// PDF axis only: the other stays exactly as it was.
/// </summary>
public static class SelectionArrange
{
    /// <summary>How far off, in points, still counts as in place: under anything the fields show.</summary>
    private const double InPlacePt = 0.01;

    /// <summary>
    /// The PDF axis the displayed horizontal (rightwards) or vertical
    /// (downwards) runs along, and whether it runs the way that axis grows.
    /// </summary>
    public static (bool X, bool Forward) PdfAxis(bool horizontal, PageRotation rotation) => rotation switch
    {
        PageRotation.Clockwise90 => (!horizontal, true),
        PageRotation.Clockwise180 => (horizontal, !horizontal),
        PageRotation.Clockwise270 => (!horizontal, false),
        _ => (horizontal, horizontal),
    };

    /// <summary>
    /// Each of <paramref name="items"/> with its edge on the edge of the box
    /// around them all, in the same order; null when all already are.
    /// </summary>
    public static IReadOnlyList<AnnotationRect>? Aligned(IReadOnlyList<AnnotationRect> items, AlignEdge edge, PageRotation rotation)
    {
        var (x, forward) = PdfAxis(edge is AlignEdge.Left or AlignEdge.Center or AlignEdge.Right, rotation);
        var (low, high) = (items.Min(item => Span(item, x).Low), items.Max(item => Span(item, x).High));
        var toLow = edge is AlignEdge.Left or AlignEdge.Top ? forward : !forward;
        // Exact for the item that set the edge: it moves by zero, not by a rounding error.
        var offsets = items.Select(item => Span(item, x)).Select(span => edge is AlignEdge.Center or AlignEdge.Middle
            ? (low + high) / 2 - (span.Low + span.High) / 2 : toLow ? low - span.Low : high - span.High).ToArray();
        return offsets.All(offset => Math.Abs(offset) < InPlacePt) ? null : [.. items.Select((item, at) => Shifted(item, x, offsets[at]))];
    }

    /// <summary>
    /// <paramref name="items"/> with equal gaps along one displayed axis, in
    /// the same order: the two outermost stay, and items that overlap get
    /// equal overlaps. Null when they already are. Three items or more. As in
    /// the GTK shell, one that spans the others (a frame and what it holds) has
    /// no even spacing: those may change places, and move again on each press.
    /// </summary>
    public static IReadOnlyList<AnnotationRect>? Distributed(IReadOnlyList<AnnotationRect> items, bool horizontal, PageRotation rotation)
    {
        var (x, forward) = PdfAxis(horizontal, rotation);
        // As displayed: along an axis the turn runs backwards, an item starts at its high edge.
        var spans = items.Select(item => Span(item, x) is var span && forward ? span : (Low: -span.High, High: -span.Low)).ToArray();
        var order = Enumerable.Range(0, items.Count).OrderBy(at => spans[at].Low).ThenBy(at => spans[at].High).ThenBy(at => Span(items[at], !x).Low).ToArray();
        var gap = (spans[order[^1]].High - spans[order[0]].Low - spans.Sum(span => span.High - span.Low)) / (items.Count - 1);
        var offsets = new double[items.Count];
        var next = spans[order[0]].High + gap;
        foreach (var at in order[1..^1])
        {
            offsets[at] = (next - spans[at].Low) * (forward ? 1 : -1);
            next += spans[at].High - spans[at].Low + gap;
        }
        return offsets.All(offset => Math.Abs(offset) < InPlacePt) ? null : [.. items.Select((item, at) => Shifted(item, x, offsets[at]))];
    }

    /// <summary>The largest displayed width (or height) among <paramref name="items"/>; null unless two can take one.</summary>
    public static double? LargestSide(IEnumerable<AnnotationRect> items, bool width, PageRotation rotation)
    {
        var sides = items.Select(item => Side(item, PdfAxis(width, rotation).X)).Where(side => !BoxFrame.IsFlat(side)).ToArray();
        return sides.Length < 2 ? null : sides.Max();
    }

    /// <summary>
    /// <paramref name="item"/> with its displayed width (or height) made
    /// <paramref name="side"/>, from its displayed top-left corner. A side with
    /// no extent, a rule's thickness, stays as it is.
    /// </summary>
    public static AnnotationRect Matched(AnnotationRect item, double side, bool width, PageRotation rotation)
    {
        var (x, forward) = PdfAxis(width, rotation);
        var grow = side - Side(item, x);
        if (BoxFrame.IsFlat(Side(item, x)) || Math.Abs(grow) < InPlacePt) return item;
        var sized = x ? item with { Width = side } : item with { Height = side };
        return forward ? sized : Shifted(sized, x, -grow);
    }

    /// <summary><see cref="Matched"/> with the other side in proportion, for an image any other would slant.</summary>
    public static AnnotationRect MatchedInProportion(AnnotationRect item, double side, bool width, PageRotation rotation)
    {
        var (x, _) = PdfAxis(width, rotation);
        var matched = Matched(item, side, width, rotation);
        return matched == item ? item : Matched(matched, Side(item, !x) * side / Side(item, x), !width, rotation);
    }

    private static double Side(AnnotationRect box, bool x) => x ? box.Width : box.Height;

    /// <summary><paramref name="box"/> in the middle of <paramref name="page"/> along one displayed axis; null when it already is.</summary>
    public static AnnotationRect? Centered(AnnotationRect box, bool horizontal, PageDimensions page)
    {
        var (x, _) = PdfAxis(horizontal, page.Rotation);
        var quarter = page.Rotation is PageRotation.Clockwise90 or PageRotation.Clockwise270;
        // The sheet's own side along that axis: a quarter turn swapped the displayed ones.
        var middle = x ? page.OriginXPt + (quarter ? page.HeightPt : page.WidthPt) / 2 : page.OriginYPt + (quarter ? page.WidthPt : page.HeightPt) / 2;
        var (low, high) = Span(box, x);
        var by = middle - (low + high) / 2;
        return Math.Abs(by) < InPlacePt ? null : Shifted(box, x, by);
    }

    private static (double Low, double High) Span(AnnotationRect box, bool x) => x ? (box.X, box.X + box.Width) : (box.Y, box.Y + box.Height);

    private static AnnotationRect Shifted(AnnotationRect box, bool x, double by) => x ? box with { X = box.X + by } : box with { Y = box.Y + by };
}
