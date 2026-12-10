namespace Pdf.Windows.Viewer;

/// <summary>
/// Which page-rail rows get a thumbnail, and the box it fills (GTK
/// <c>document/rail/window.rs</c> and <c>rail/row.rs</c>): the rows on
/// screen first, then a few below and above, and nothing further away. Pure
/// arithmetic over row indices, so what a 1600-page rail lives on is tested
/// without a window.
/// </summary>
public static class RailWindow
{
    /// <summary>Rows rendered before the rail has been laid out: a rail opens at its top.</summary>
    public const int FirstRows = 6;

    /// <summary>Rows rendered beyond each end of the visible ones, so a short scroll finds them painted.</summary>
    public const int MarginRows = 3;

    /// <summary>
    /// Rows beyond each end of the visible ones whose thumbnail stays up.
    /// Further away a row goes back to its placeholder, so a long scroll does
    /// not keep every page's pixels alive.
    /// </summary>
    public const int KeptRows = 12;

    /// <summary>The width, in DIPs, every rail thumbnail is drawn at.</summary>
    public const int ThumbnailWidth = 96;

    private const int MinThumbnailHeight = 24;
    private const int MaxThumbnailHeight = 2 * ThumbnailWidth;
    private const double PointsPerInch = 72;

    /// <summary>
    /// The rows to render, nearest first: the visible ones top to bottom,
    /// then the margin, alternating below and above. Before the rail has a
    /// layout (<paramref name="visible"/> null), the first <see cref="FirstRows"/>.
    /// </summary>
    public static IReadOnlyList<int> Wanted(int count, PageWindow? visible)
    {
        if (Clamp(count, visible) is not { } window) return [.. Enumerable.Range(0, Math.Min(count, FirstRows))];
        var rows = Enumerable.Range(window.First, window.Last - window.First + 1).ToList();
        for (var step = 1; step <= MarginRows; step++)
        {
            if (window.Last + step < count) rows.Add(window.Last + step);
            if (window.First - step >= 0) rows.Add(window.First - step);
        }
        return rows;
    }

    /// <summary>The rows whose thumbnail may stay on screen.</summary>
    public static PageWindow Kept(int count, PageWindow? visible) => Clamp(count, visible) is { } window
        ? window.Expand(KeptRows, count)
        : count == 0 ? PageWindow.Empty : new PageWindow(0, Math.Min(count, FirstRows + KeptRows) - 1);

    /// <summary>
    /// The thumbnail box for a page <paramref name="widthPt"/> by
    /// <paramref name="heightPt"/> as drawn: <see cref="ThumbnailWidth"/> wide
    /// and as tall as its proportions make it, within limits, so a ribbon is
    /// still clickable and a banner no taller than the rail. Sized before
    /// anything renders, so a thumbnail landing later moves no row.
    /// </summary>
    public static (int Width, int Height) ThumbnailSize(double widthPt, double heightPt)
    {
        var aspect = heightPt / widthPt;
        var height = double.IsFinite(aspect) && aspect > 0
            ? (int)Math.Round(ThumbnailWidth * aspect, MidpointRounding.AwayFromZero)
            // A page with no size to speak of still gets a page-shaped row.
            : (int)Math.Round(ThumbnailWidth * 297.0 / 210.0, MidpointRounding.AwayFromZero);
        return (ThumbnailWidth, Math.Clamp(height, MinThumbnailHeight, MaxThumbnailHeight));
    }

    /// <summary>
    /// The DPI that renders a page <paramref name="widthPt"/> wide
    /// <paramref name="targetWidthPx"/> device pixels wide, never more: a
    /// postage stamp is not rendered at thousands of DPI to fill a box.
    /// Clamped to 8–300.
    /// </summary>
    public static uint ThumbnailDpi(double widthPt, double targetWidthPx) =>
        (uint)Math.Clamp(Math.Floor(Math.Max(targetWidthPx, 1) * PointsPerInch / Math.Max(widthPt, 1)), 8, 300);

    /// <summary><paramref name="visible"/> inside <paramref name="count"/> rows: a range from a longer rail is cut down, not trusted.</summary>
    private static PageWindow? Clamp(int count, PageWindow? visible)
    {
        if (visible is not { } window || count == 0 || window.Last < window.First) return null;
        var last = Math.Min(window.Last, count - 1);
        return new PageWindow(Math.Min(Math.Max(window.First, 0), last), last);
    }
}
