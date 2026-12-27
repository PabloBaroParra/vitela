using System.Globalization;

namespace Pdf.Windows.Viewer;

/// <summary>
/// The status bar's page size (GTK #763): the page as it is shown, turn
/// included, in the unit the reader chose. Zoom only changes pixels, never this.
/// </summary>
public static class PageSizeText
{
    /// <summary>"210 × 297 mm", or nothing for a page without usable dimensions.</summary>
    public static string Display(double widthPt, double heightPt, MeasureUnit unit = MeasureUnit.Mm) =>
        IsUsable(widthPt) && IsUsable(heightPt)
            ? $"{Number(widthPt, unit)} × {Number(heightPt, unit)} {unit.Symbol()}"
            : "";

    private static string Number(double points, MeasureUnit unit) =>
        unit.OfPoints(points).ToString("F" + unit.SizeDecimals(), CultureInfo.InvariantCulture);

    private static bool IsUsable(double points) => double.IsFinite(points) && points > 0;
}
