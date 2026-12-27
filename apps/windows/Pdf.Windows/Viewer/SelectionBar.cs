using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>The rules of the bar that floats beside selected text (GTK #768, #868, #870), free of WinUI.</summary>
internal static class SelectionBar
{
    /// <summary>
    /// Whether the bar may show: a finished drag is still what is selected, no
    /// mode or armed tool owns the page, and neither Organize nor a dialog has
    /// the window.
    /// </summary>
    public static bool MayShow(bool offered, bool dragging, bool modeOn, bool toolArmed, bool organizing, bool dialogOpen) =>
        offered && !dragging && !modeOn && !toolArmed && !organizing && !dialogOpen;

    /// <summary>The box around every selected line, or null with none.</summary>
    public static AnnotationRect? Around(IReadOnlyList<AnnotationRect> lines)
    {
        if (lines.Count == 0) return null;
        var left = lines.Min(line => line.X);
        var bottom = lines.Min(line => line.Y);
        return new(left, bottom, lines.Max(line => line.X + line.Width) - left, lines.Max(line => line.Y + line.Height) - bottom);
    }

    /// <summary>What Find looks for: the selected words joined by single spaces, which search matches to any spacing and line break on the page.</summary>
    public static string Query(string text) => string.Join(' ', text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries));
}
