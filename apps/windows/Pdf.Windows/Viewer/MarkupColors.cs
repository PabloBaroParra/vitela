using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>
/// The colour new highlights, underlines and strikeouts are drawn in, and the
/// colours lately used (GTK #866). It outlives the open document; a new window
/// starts in yellow, with the recent colours <see cref="DrawingPresetStore"/> kept.
/// </summary>
public sealed class MarkupColors
{
    public const int MaxRecent = 6;

    /// <summary>Yellow, green, blue, pink and red, each with its locale key. The first is a fresh window's colour.</summary>
    public static IReadOnlyList<(AnnotationColor Color, string Key)> Presets { get; } =
    [
        (new(0xFF, 0xDC, 0x00), "annotate-color-yellow"),
        (new(0x7E, 0xD3, 0x21), "annotate-color-green"),
        (new(0x4F, 0xC3, 0xF7), "annotate-color-blue"),
        (new(0xFF, 0x80, 0xC0), "annotate-color-pink"),
        (new(0xFF, 0x3B, 0x30), "annotate-color-red"),
    ];

    private readonly List<AnnotationColor> _recent = [];

    public AnnotationColor Current { get; private set; } = Presets[0].Color;

    /// <summary>Newest first, each colour once, at most <see cref="MaxRecent"/>.</summary>
    public IReadOnlyList<AnnotationColor> Recent => _recent;

    /// <summary>The recent colours a list that already shows the presets still has to add.</summary>
    public IReadOnlyList<AnnotationColor> RecentBeyondPresets => [.. _recent.Where(color => KeyOf(color) is null)];

    /// <summary>New marks use <paramref name="color"/>, which also becomes the newest recent colour.</summary>
    public void Choose(AnnotationColor color)
    {
        Current = color;
        Remember(color);
    }

    /// <summary>A colour used elsewhere: recent, but not the one new marks take.</summary>
    public void Remember(AnnotationColor color)
    {
        _recent.Remove(color);
        _recent.Insert(0, color);
        if (_recent.Count > MaxRecent) _recent.RemoveAt(MaxRecent);
    }

    /// <summary>What a new annotation of this kind is drawn in: only text markup takes the chosen colour.</summary>
    public AnnotationColor For(AnnotationKind kind) =>
        kind is AnnotationKind.Highlight or AnnotationKind.Underline or AnnotationKind.Strikeout ? Current : Presets[0].Color;

    /// <summary>The locale key of a preset, or null for any other colour.</summary>
    public static string? KeyOf(AnnotationColor color) => Presets.FirstOrDefault(preset => preset.Color == color).Key;

    public static string Hex(AnnotationColor color) => $"#{color.R:X2}{color.G:X2}{color.B:X2}";
}
