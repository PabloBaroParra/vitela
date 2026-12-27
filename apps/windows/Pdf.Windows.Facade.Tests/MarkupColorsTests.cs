using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>The colour new text markup is drawn in (GTK #866).</summary>
internal static class MarkupColorsTests
{
    public static Task RunAsync()
    {
        var colors = new MarkupColors();
        AnnotationColor yellow = new(255, 220, 0), blue = MarkupColors.Presets[2].Color, other = new(1, 2, 0xAB);
        Check(colors.Current == yellow && colors.Recent.Count == 0, "a fresh window marks in yellow, as before");

        colors.Choose(blue);
        foreach (var kind in new[] { AnnotationKind.Highlight, AnnotationKind.Underline, AnnotationKind.Strikeout })
            Check(colors.For(kind) == blue, $"{kind} takes the chosen colour");
        foreach (var kind in new[] { AnnotationKind.Ink, AnnotationKind.Shape, AnnotationKind.TextNote })
            Check(colors.For(kind) == yellow, $"{kind} keeps its own colour");

        colors.Remember(other);
        Check(colors.Current == blue && colors.Recent.SequenceEqual([other, blue]), "a colour used elsewhere is only recent");
        colors.Choose(blue);
        Check(colors.Recent.SequenceEqual([blue, other]), "a repeat moves to the front");
        colors.Remember(other);
        Check(colors.Recent.Contains(blue) && colors.RecentBeyondPresets.SequenceEqual([other]), "a list with the presets adds only the other recent colours");
        for (byte i = 0; i < MarkupColors.MaxRecent; i++) colors.Remember(new(i, i, i));
        Check(colors.Recent.Count == MarkupColors.MaxRecent && colors.Recent[0] == new AnnotationColor(5, 5, 5) && !colors.Recent.Contains(blue), "the oldest are dropped");

        Check(MarkupColors.KeyOf(blue) == "annotate-color-blue" && MarkupColors.KeyOf(other) is null, "only presets have a name");
        Check(MarkupColors.Hex(other) == "#0102AB", "any other colour is named by its value");
        return Task.CompletedTask;
    }

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }
}
