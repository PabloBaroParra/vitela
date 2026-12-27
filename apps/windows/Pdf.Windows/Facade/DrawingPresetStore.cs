using System.Globalization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows.Facade;

/// <summary>
/// Remembers between runs what the ink and shape tools draw with and the
/// colours lately used (GTK #842, #846), as a few lines of text:
/// <c>ink 4 75 dashed</c>, <c>shape 1 100 solid</c>, <c>recent #RRGGBB …</c>.
/// A line that is missing, damaged or holds a value the menus do not offer
/// keeps the default, and what cannot be written still holds until the window
/// closes.
/// </summary>
public sealed class DrawingPresetStore(string path)
{
    private static readonly (string Name, AnnotationKind Tool)[] Tools = [("ink", AnnotationKind.Ink), ("shape", AnnotationKind.Shape)];

    public static string DefaultPath => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "Vitela",
        "drawing-presets.txt");

    public void Load(DrawingStyles styles, MarkupColors colors)
    {
        string[] lines;
        try
        {
            if (!File.Exists(path)) return;
            lines = [.. File.ReadLines(path).Take(Tools.Length + 1)];
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            return;
        }
        foreach (var line in lines)
        {
            var words = line.Split(' ', StringSplitOptions.RemoveEmptyEntries);
            if (words is ["recent", .. var recent])
            {
                // Oldest first, so the newest ends in front.
                foreach (var color in recent.Select(ParseColor).OfType<AnnotationColor>().Take(MarkupColors.MaxRecent).Reverse()) colors.Remember(color);
            }
            else if (words is [var name, _, _, _] && Tools.FirstOrDefault(tool => tool.Name == name) is { Name: not null } known && ParseStyle(words) is { } style)
            {
                styles.Set(known.Tool, style);
            }
        }
    }

    /// <summary>False when the presets could not be written.</summary>
    public bool Save(DrawingStyles styles, MarkupColors colors)
    {
        var lines = Tools.Select(tool => styles.For(tool.Tool) is { Stroke: { } stroke } style
            ? string.Create(CultureInfo.InvariantCulture, $"{tool.Name} {stroke.WidthPt} {style.OpacityPercent} {DashName(stroke.Dash)}")
            : tool.Name).Append(string.Join(' ', colors.Recent.Select(MarkupColors.Hex).Prepend("recent")));
        try
        {
            if (Path.GetDirectoryName(path) is { Length: > 0 } directory) Directory.CreateDirectory(directory);
            File.WriteAllLines(path, lines);
            return true;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            return false;
        }
    }

    private static string DashName(DashPattern dash) => dash.ToString().ToLowerInvariant();

    private static AnnotationStyle? ParseStyle(string[] words)
    {
        if (!byte.TryParse(words[1], NumberStyles.None, CultureInfo.InvariantCulture, out var width) || !AnnotationStyles.Widths.Contains(width)
            || !byte.TryParse(words[2], NumberStyles.None, CultureInfo.InvariantCulture, out var opacity) || !AnnotationStyles.Opacities.Contains(opacity)) return null;
        foreach (var dash in AnnotationStyles.Dashes)
            if (DashName(dash) == words[3]) return new(opacity, new(width, dash));
        return null;
    }

    private static AnnotationColor? ParseColor(string text) =>
        text is ['#', _, _, _, _, _, _] && uint.TryParse(text.AsSpan(1), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out var rgb)
            ? new((byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb)
            : null;
}
