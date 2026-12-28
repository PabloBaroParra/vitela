using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>Where the rotation handle is, in the pixels of its page as drawn.</summary>
/// <param name="At">The middle of the handle.</param>
/// <param name="Foot">Where the line from it meets the box.</param>
internal readonly record struct TurnHandlePlace(PlacedPoint At, PlacedPoint Foot);

/// <summary>The arithmetic of the rotation handle (GTK #950, <c>content_edit/geometry.rs</c>).</summary>
internal static class TurnHandle
{
    /// <summary>How far its middle is from the box, at any zoom.</summary>
    public const double GapPx = 24;
    /// <summary>To the outside of its ring.</summary>
    public const double RadiusPx = 6;
    /// <summary>What the angle keeps to with Shift held.</summary>
    private const double StepDegrees = 15;
    /// <summary>Without Shift, how near a whole quarter it has to be to become one.</summary>
    private const double QuarterCling = 2;

    /// <summary>
    /// Outside the middle of <paramref name="box"/>'s top edge, as drawn;
    /// under the bottom one where the page has no room for it there, and
    /// inside the top one where it has none either. A box that runs off the
    /// page has it at the page's edge.
    /// </summary>
    public static TurnHandlePlace Place(PlacedRect box, double pageWidth, double pageHeight)
    {
        bool Fits(double y) => y >= RadiusPx && y <= pageHeight - RadiusPx;
        // Not Math.Clamp, which will not have a page smaller than the handle.
        static double OnPage(double at, double end) => Math.Max(RadiusPx, Math.Min(at, end - RadiusPx));
        var (top, bottom) = (box.Top, box.Top + box.Height);
        var (y, edge) = Fits(top - GapPx) ? (top - GapPx, top) : Fits(bottom + GapPx) ? (bottom + GapPx, bottom) : (top + GapPx, top);
        var x = box.Left + box.Width / 2;
        return new(new(OnPage(x, pageWidth), OnPage(y, pageHeight)), new(x, edge));
    }

    /// <summary>
    /// How far a pointer gone from <paramref name="from"/> to
    /// <paramref name="to"/> has turned round <paramref name="centre"/>, all in
    /// PDF page space: clockwise as the page is drawn, over -180 and up to 180.
    /// Null with either of them on the centre.
    /// </summary>
    public static double? Turned(AnnotationPoint centre, AnnotationPoint from, AnnotationPoint to)
    {
        if (from == centre || to == centre) return null;
        // Counterclockwise in the file's frame, where up is more. A turn of the page takes both alike.
        double Angle(AnnotationPoint point) => Math.Atan2(point.Y - centre.Y, point.X - centre.X);
        return HalfTurn((Angle(from) - Angle(to)) * 180 / Math.PI);
    }

    /// <summary>
    /// The turn to make of <paramref name="turn"/> for something at the angle
    /// <paramref name="from"/>: to a whole step of the angle it comes to with
    /// <paramref name="steps"/>, and otherwise to a whole quarter if about there.
    /// </summary>
    public static double Settled(double from, double turn, bool steps)
    {
        var angle = from + turn;
        double Nearest(double step) => Math.Round(angle / step, MidpointRounding.AwayFromZero) * step;
        if (steps) return HalfTurn(Nearest(StepDegrees) - from);
        return Math.Abs(angle - Nearest(90)) <= QuarterCling ? HalfTurn(Nearest(90) - from) : turn;
    }

    /// <summary><paramref name="point"/> turned round <paramref name="centre"/>, clockwise as drawn, both in pixels.</summary>
    public static PlacedPoint About(PlacedPoint centre, PlacedPoint point, double degrees)
    {
        var (sin, cos) = Math.SinCos(degrees * Math.PI / 180);
        var (x, y) = (point.Left - centre.Left, point.Top - centre.Top);
        return new(centre.Left + x * cos - y * sin, centre.Top + x * sin + y * cos);
    }

    private static double HalfTurn(double degrees)
    {
        var turn = degrees % 360;
        return turn > 180 ? turn - 360 : turn <= -180 ? turn + 360 : turn;
    }
}
