using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>Resolves a form placement gesture in unrotated PDF page space.</summary>
internal static class FormPlacementRect
{
    public static PdfCoreRect Resolve(AnnotationPoint origin, AnnotationPoint end, PageDimensions page,
        double clickWidth, double clickHeight)
    {
        var (width, height) = page.Rotation is PageRotation.Clockwise90 or PageRotation.Clockwise270
            ? (page.HeightPt, page.WidthPt) : (page.WidthPt, page.HeightPt);
        if (width <= 0 || height <= 0) return new PdfCoreRect(0, 0, 0, 0);

        var (left, bottom) = (page.OriginXPt, page.OriginYPt);
        var (right, top) = (left + width, bottom + height);
        var startX = Math.Clamp(origin.X, left, right);
        var startY = Math.Clamp(origin.Y, bottom, top);
        var endX = Math.Clamp(end.X, left, right);
        var endY = Math.Clamp(end.Y, bottom, top);
        var dx = endX - startX;
        var dy = endY - startY;
        if (dx * dx + dy * dy < 64)
        {
            var boxWidth = Math.Min(clickWidth, width);
            var boxHeight = Math.Min(clickHeight, height);
            return new PdfCoreRect(Math.Min(startX, right - boxWidth),
                Math.Max(startY - boxHeight, bottom), boxWidth, boxHeight);
        }

        var x = Math.Min(startX, endX);
        var y = Math.Min(startY, endY);
        return new PdfCoreRect(x, y, Math.Min(Math.Max(4, Math.Abs(dx)), right - x),
            Math.Min(Math.Max(4, Math.Abs(dy)), top - y));
    }
}
