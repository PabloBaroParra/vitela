using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>
/// The arrow keys on the selection (GTK #898): one point a press, ten with
/// Shift, in the direction the reader sees on the page.
/// </summary>
internal static class SelectionNudge
{
    private const double StepPt = 1;
    private const double FarStepPt = 10;

    /// <summary>How far <paramref name="key"/> moves the selection, right and down as displayed; null for any other key or modifier.</summary>
    public static (double Right, double Down)? Pressed(string key, ShortcutModifiers held)
    {
        if (held is not (ShortcutModifiers.None or ShortcutModifiers.Shift)) return null;
        var step = held == ShortcutModifiers.Shift ? FarStepPt : StepPt;
        return key switch
        {
            "Left" => (-step, 0),
            "Right" => (step, 0),
            "Up" => (0, -step),
            "Down" => (0, step),
            _ => null,
        };
    }

    /// <summary><paramref name="box"/> moved by <paramref name="step"/>; null when no part of it would be left on the page.</summary>
    public static AnnotationRect? Moved(AnnotationRect box, (double Right, double Down) step, PageDimensions page)
    {
        var was = BoxFrame.Shown(box, page);
        var now = was with { Left = was.Left + step.Right, Top = was.Top + step.Down };
        return BoxFrame.Accepts(was, now, page) ? BoxFrame.ToPdf(box, was, now, page.Rotation) : null;
    }
}
