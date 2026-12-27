using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>Where Ctrl+D puts the copy of an annotation (GTK #850).</summary>
public static class AnnotationDuplicate
{
    /// <summary>How far a copy lands from its original, right and down as the page is drawn, in points.</summary>
    public const double StepPt = 10;

    /// <summary>
    /// The move from <paramref name="bounds"/> to the copy, in the page's own
    /// space: one step right and down as drawn, slid back inside the page, so
    /// repeats pile up at an edge instead of leaving it.
    /// </summary>
    public static (double Dx, double Dy) Offset(AnnotationRect bounds, PageDimensions page)
    {
        var (dx, dy) = page.Rotation switch
        {
            PageRotation.Clockwise90 => (StepPt, StepPt),
            PageRotation.Clockwise180 => (-StepPt, StepPt),
            PageRotation.Clockwise270 => (-StepPt, -StepPt),
            _ => (StepPt, -StepPt),
        };
        var (width, height) = FreeTextInput.UnrotatedPageSize(page);
        return (Inside(bounds.X + dx, bounds.Width, page.OriginXPt, width) - bounds.X,
            Inside(bounds.Y + dy, bounds.Height, page.OriginYPt, height) - bounds.Y);
    }

    /// <summary>What is bigger than the page starts at the page's own corner.</summary>
    private static double Inside(double start, double length, double pageStart, double pageLength) =>
        Math.Clamp(start, pageStart, Math.Max(pageStart, pageStart + pageLength - length));
}
