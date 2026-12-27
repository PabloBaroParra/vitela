using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>
/// The width, opacity and line style the ink and shape tools draw with
/// (GTK #823, #827, #834). Each tool has its own, so changing one leaves the
/// other alone; <see cref="DrawingPresetStore"/> keeps them between runs.
/// </summary>
public sealed class DrawingStyles
{
    private readonly Dictionary<AnnotationKind, AnnotationStyle> _styles = new()
    {
        [AnnotationKind.Ink] = new(100, new(1, DashPattern.Solid)),
        [AnnotationKind.Shape] = new(100, new(1, DashPattern.Solid)),
    };

    /// <summary>Null for no tool, and for one that draws no line.</summary>
    public AnnotationStyle? For(AnnotationKind? tool) => tool is { } kind ? _styles.GetValueOrDefault(kind) : null;

    /// <summary>False when the tool draws no line.</summary>
    public bool Set(AnnotationKind tool, AnnotationStyle style)
    {
        if (!_styles.ContainsKey(tool)) return false;
        _styles[tool] = style;
        return true;
    }
}
