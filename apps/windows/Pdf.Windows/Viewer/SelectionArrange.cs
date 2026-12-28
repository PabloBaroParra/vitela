using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>The six ways to line items up, named as the reader sees the page.</summary>
public enum AlignEdge { Left, Center, Right, Top, Middle, Bottom }

/// <summary>
/// Where aligning and centering put a selection (GTK #887, #889). Edges are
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
