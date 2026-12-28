using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>The words of mirroring and turning the selected images and shapes (GTK #946, #948).</summary>
internal static class SelectionTransform
{
    /// <summary>The position card's buttons, in order, with what each one does.</summary>
    public static readonly IReadOnlyList<(string Label, string Name, ContentTransform Change)> Buttons =
    [
        ("mirror-button-horizontal", "mirror-horizontal", new(ContentTransformKind.MirrorHorizontally)),
        ("mirror-button-vertical", "mirror-vertical", new(ContentTransformKind.MirrorVertically)),
        ("rotate-left", "rotate-left", new(ContentTransformKind.Turn, -90)),
        ("rotate-right", "rotate-right", new(ContentTransformKind.Turn, 90)),
    ];

    public static string DoneKey(ContentTransform change) => change.Kind switch
    {
        ContentTransformKind.MirrorHorizontally => "mirror-done-horizontal",
        ContentTransformKind.MirrorVertically => "mirror-done-vertical",
        _ => "rotate-done",
    };

    public static string RefusalKey(ContentTransform change, ContentTransformRefusal refusal) => (change.Kind == ContentTransformKind.Turn, refusal) switch
    {
        (true, ContentTransformRefusal.Text) => "rotate-text",
        (true, ContentTransformRefusal.DrawnAgain) => "rotate-drawn-again",
        (true, ContentTransformRefusal.Collapses) => "rotate-collapses",
        (true, _) => "rotate-unmeasured",
        (_, ContentTransformRefusal.Text) => "mirror-text",
        (_, ContentTransformRefusal.DrawnAgain) => "mirror-drawn-again",
        _ => "mirror-collapses",
    };
}
