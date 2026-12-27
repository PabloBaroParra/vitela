using System.Globalization;

namespace Pdf.Windows.Viewer;

/// <summary>
/// The status bar's page size (GTK #763): the page as it is shown, turn
/// included, in whole millimetres. Zoom only changes pixels, never this.
/// </summary>
public static class PageSizeText
{
    private const double MillimetresPerPoint = 25.4 / 72.0;

    /// <summary>"210 × 297 mm", or nothing for a page without usable dimensions.</summary>
    public static string Display(double widthPt, double heightPt) =>
        IsUsable(widthPt) && IsUsable(heightPt)
            ? string.Create(CultureInfo.InvariantCulture, $"{widthPt * MillimetresPerPoint:F0} × {heightPt * MillimetresPerPoint:F0} mm")
            : "";

    private static bool IsUsable(double points) => double.IsFinite(points) && points > 0;
}
