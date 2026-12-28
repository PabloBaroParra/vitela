using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>
/// The words of Bring forward, Send backward, Bring to front and Send to back
/// (GTK #935), and their keys: the two right of 0 and P, with Shift for all the
/// way. By position, not by letter: "[" and "]" need AltGr on many keyboards.
/// </summary>
internal static class SelectionOrder
{
    /// <summary><c>VK_OEM_6</c>, "]" on a US keyboard.</summary>
    private const int ForwardKey = 221;
    /// <summary><c>VK_OEM_4</c>, "[" on a US keyboard.</summary>
    private const int BackwardKey = 219;

    public static (int Key, ShortcutModifiers Held) Shortcut(ContentRestack to) => to switch
    {
        ContentRestack.Forward => (ForwardKey, ShortcutModifiers.Control),
        ContentRestack.Backward => (BackwardKey, ShortcutModifiers.Control),
        ContentRestack.ToFront => (ForwardKey, ShortcutModifiers.Control | ShortcutModifiers.Shift),
        _ => (BackwardKey, ShortcutModifiers.Control | ShortcutModifiers.Shift),
    };

    /// <summary>The key as this keyboard prints it: <paramref name="printed"/> answers a key's character, or NUL.</summary>
    public static string? ShortcutLabel(ContentRestack to, Func<int, char> printed)
    {
        var (key, held) = Shortcut(to);
        var character = printed(key);
        if (character <= ' ') return null;
        return (held.HasFlag(ShortcutModifiers.Shift) ? "Ctrl+Shift+" : "Ctrl+") + char.ToUpperInvariant(character);
    }

    public static string LabelKey(ContentRestack to) => to switch
    {
        ContentRestack.Forward => "restack-forward",
        ContentRestack.Backward => "restack-backward",
        ContentRestack.ToFront => "restack-to-front",
        _ => "restack-to-back",
    };

    public static string DoneKey(ContentRestack to) => to switch
    {
        ContentRestack.Forward => "restack-done-forward",
        ContentRestack.Backward => "restack-done-backward",
        ContentRestack.ToFront => "restack-done-to-front",
        _ => "restack-done-to-back",
    };

    public static string RefusalKey(ContentRestackRefusal refusal) => refusal switch
    {
        ContentRestackRefusal.NothingAbove => "restack-nothing-above",
        ContentRestackRefusal.NothingBelow => "restack-nothing-below",
        ContentRestackRefusal.AlreadyFront => "restack-already-front",
        ContentRestackRefusal.AlreadyBack => "restack-already-back",
        ContentRestackRefusal.InForm => "restack-in-form",
        ContentRestackRefusal.MarkedContent => "restack-marked-content",
        ContentRestackRefusal.TextClip => "restack-text-clip",
        _ => "restack-spacing-operator",
    };

    public static string RefusalKey(AnnotationRestackRefusal refusal) => refusal switch
    {
        AnnotationRestackRefusal.NotFound => "annotate-selection-gone",
        AnnotationRestackRefusal.FromFile => "restack-file-annotation",
        AnnotationRestackRefusal.NotPainted => "restack-not-painted",
        AnnotationRestackRefusal.Locked => "annotate-comment-locked-change",
        AnnotationRestackRefusal.NothingAbove => "restack-nothing-above",
        AnnotationRestackRefusal.NothingBelow => "restack-nothing-below",
        AnnotationRestackRefusal.AlreadyFront => "restack-already-front",
        _ => "restack-already-back",
    };
}
