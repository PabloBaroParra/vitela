using System.Globalization;
using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>A box as the reader sees it: points from the displayed page's top-left corner, X right and Y down.</summary>
public readonly record struct ShownBox(double Left, double Top, double Width, double Height);

/// <summary>One of the four numbers of a <see cref="ShownBox"/>.</summary>
public enum BoxField { X, Y, Width, Height }

/// <summary>
/// The selection's numbers and the page's boxes, both ways (GTK
/// <c>inspector/frame.rs</c>). PDF space starts bottom-left and never turns,
/// so on a turned page a typed value goes back by the turn's own arithmetic,
/// and an axis nobody typed in stays exactly where it was. That arithmetic is
/// here, in points and double precision, rather than the core's
/// <c>PlaceRect</c>, which places an overlay in pixels.
/// </summary>
public static class BoxFrame
{
    /// <summary>The smallest side a typed size may give a box: what a corner drag stops at.</summary>
    public const double MinSidePt = 4;

    /// <summary>The largest page side PDF allows (ISO 32000-1, Annex C: 200 inches).</summary>
    private const double MaxExtentPt = 14_400;

    /// <summary>pdf_edit's <c>is_flat</c>: a side that is a line's thickness, which cannot be stretched.</summary>
    public static bool IsFlat(double extent) => Math.Abs(extent) <= 1e-6;

    public static bool IsSize(BoxField field) => field is BoxField.Width or BoxField.Height;

    public static double Of(ShownBox box, BoxField field) => field switch
    {
        BoxField.X => box.Left,
        BoxField.Y => box.Top,
        BoxField.Width => box.Width,
        _ => box.Height,
    };

    /// <summary>Where the PDF-space <paramref name="rect"/> is drawn on <paramref name="page"/>.</summary>
    public static ShownBox Shown(AnnotationRect rect, PageDimensions page)
    {
        var (x, y) = (rect.X - page.OriginXPt, rect.Y - page.OriginYPt);
        return page.Rotation switch
        {
            PageRotation.Clockwise90 => new(y, x, rect.Height, rect.Width),
            PageRotation.Clockwise180 => new(page.WidthPt - x - rect.Width, y, rect.Width, rect.Height),
            PageRotation.Clockwise270 => new(page.WidthPt - y - rect.Height, page.HeightPt - x - rect.Width, rect.Height, rect.Width),
            _ => new(x, page.HeightPt - y - rect.Height, rect.Width, rect.Height),
        };
    }

    /// <summary>
    /// <paramref name="was"/> with one number set. With
    /// <paramref name="locked"/>, one side carries the other along in
    /// proportion, unless the box is flat and has none to keep.
    /// </summary>
    public static ShownBox Edited(ShownBox was, BoxField field, double value, bool locked)
    {
        var proportional = locked && !IsFlat(was.Width) && !IsFlat(was.Height);
        return field switch
        {
            BoxField.X => was with { Left = value },
            BoxField.Y => was with { Top = value },
            BoxField.Width => was with { Width = value, Height = proportional ? was.Height * value / was.Width : was.Height },
            _ => was with { Height = value, Width = proportional ? was.Width * value / was.Height : was.Width },
        };
    }

    /// <summary>
    /// <paramref name="rect"/> with a corner pulled to <paramref name="pointer"/>
    /// in its own proportions, for an image any others would slant. The side
    /// pulled further, for its length, sets the size, and the shorter one stops
    /// at <see cref="MinSidePt"/>; one already smaller is not made larger.
    /// </summary>
    public static AnnotationRect PulledInProportion(AnnotationRect rect, AnnotationPoint anchor, AnnotationPoint pointer)
    {
        var (across, up) = (pointer.X - anchor.X, pointer.Y - anchor.Y);
        var floor = Math.Min(1, MinSidePt / Math.Min(rect.Width, rect.Height));
        var scale = Math.Max(floor, Math.Max(Math.Abs(across) / rect.Width, Math.Abs(up) / rect.Height));
        var (width, height) = (rect.Width * scale, rect.Height * scale);
        return new(across < 0 ? anchor.X - width : anchor.X, up < 0 ? anchor.Y - height : anchor.Y, width, height);
    }

    /// <summary>
    /// Whether the page can take <paramref name="now"/> in place of
    /// <paramref name="was"/>: no new side too small or too large, a flat side
    /// still flat, and the box still touching the page, where a pointer can
    /// reach it again.
    /// </summary>
    public static bool Accepts(ShownBox was, ShownBox now, PageDimensions page)
    {
        static bool Side(double old, double side) => side == old || (!IsFlat(old) && side is >= MinSidePt and <= MaxExtentPt);
        return double.IsFinite(now.Left) && double.IsFinite(now.Top) && Side(was.Width, now.Width) && Side(was.Height, now.Height)
            && now.Left <= page.WidthPt && now.Left + now.Width >= 0 && now.Top <= page.HeightPt && now.Top + now.Height >= 0;
    }

    /// <summary>
    /// What <paramref name="rect"/> becomes when its displayed box goes from
    /// <paramref name="was"/> to <paramref name="now"/>: resized about the
    /// displayed top-left corner, then moved.
    /// </summary>
    public static AnnotationRect ToPdf(AnnotationRect rect, ShownBox was, ShownBox now, PageRotation rotation)
    {
        var quarter = rotation is PageRotation.Clockwise90 or PageRotation.Clockwise270;
        var (width, height) = quarter ? (now.Height, now.Width) : (now.Width, now.Height);
        // The PDF edges under the displayed top-left corner stay put.
        var x = rotation is PageRotation.Clockwise180 or PageRotation.Clockwise270 && width != rect.Width ? rect.X + rect.Width - width : rect.X;
        var y = rotation is PageRotation.None or PageRotation.Clockwise270 && height != rect.Height ? rect.Y + rect.Height - height : rect.Y;
        var (right, down) = (now.Left - was.Left, now.Top - was.Top);
        var (dx, dy) = rotation switch
        {
            PageRotation.Clockwise90 => (down, right),
            PageRotation.Clockwise180 => (-right, down),
            PageRotation.Clockwise270 => (-down, -right),
            _ => (right, -down),
        };
        return new(x + dx, y + dy, width, height);
    }

    /// <summary>A typed decimal number, written with a point or a comma; null for anything else.</summary>
    public static double? ParseLength(string text) =>
        !(text.Contains('.') && text.Contains(','))
        && double.TryParse(text.Trim().Replace(',', '.'), NumberStyles.AllowLeadingSign | NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture, out var value)
        && double.IsFinite(value) ? value : null;
}
