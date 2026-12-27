using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>What the style menus offer (GTK #821 to #832), and how a style looks on the page view.</summary>
public static class AnnotationStyles
{
    public static IReadOnlyList<byte> Widths { get; } = [1, 2, 3, 4, 6, 8, 12];
    public static IReadOnlyList<byte> Opacities { get; } = [10, 25, 50, 75, 90, 100];
    public static IReadOnlyList<DashPattern> Dashes { get; } = [DashPattern.Solid, DashPattern.Dashed, DashPattern.Dotted];

    /// <summary>The style with another width or dash; null when it has no line to change.</summary>
    public static AnnotationStyle? WithStroke(this AnnotationStyle style, Func<AnnotationStroke, AnnotationStroke> change) =>
        style.Stroke is { } stroke ? style with { Stroke = change(stroke) } : null;

    /// <summary>The alpha of a mark drawn at <paramref name="full"/> when it is opaque.</summary>
    public static byte Alpha(byte full, AnnotationStyle? style) => (byte)(full * (style?.OpacityPercent ?? 100) / 100);

    /// <summary>The line's thickness on screen. A thin line stays visible however far the page is zoomed out.</summary>
    public static double Thickness(AnnotationStyle? style, double pixelsPerPoint, bool selected) =>
        Math.Max(1, (style?.Stroke?.WidthPt ?? 1) * pixelsPerPoint) + (selected ? 1 : 0);

    /// <summary>On and off lengths in line widths, as the core writes them; null for an unbroken line.</summary>
    public static IReadOnlyList<double>? DashUnits(AnnotationStyle? style) => style?.Stroke?.Dash switch
    {
        DashPattern.Dashed => [3, 3],
        DashPattern.Dotted => [1, 2],
        _ => null,
    };
}
