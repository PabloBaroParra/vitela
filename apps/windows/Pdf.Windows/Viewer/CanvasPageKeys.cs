namespace Pdf.Windows.Viewer;

/// <summary>
/// A page key the canvas answers: a toolbar page jump, or a turn to the next
/// or previous page that also gives that page the focus.
/// </summary>
internal enum CanvasPageKey { First, Previous, Next, Last, TurnNext, TurnPrevious }

/// <summary>
/// The page keys the focused canvas answers. The toolbar's — Ctrl+Home,
/// Ctrl+Up, Ctrl+Down, Ctrl+End, the First/Previous/Next/Last page buttons'
/// accelerators — because a focused scroller handles those keys itself
/// before any accelerator sees them (a line of scrolling, or nothing), so
/// the canvas maps them to the buttons' own jumps instead. And Alt+Page Down
/// / Alt+Page Up (GTK #739), which turn the page and move the focus with it
/// (<see cref="CanvasPages"/>).
/// </summary>
internal static class CanvasPageKeys
{
    /// <summary>The page key <paramref name="key"/> held with exactly <paramref name="held"/> asks for, if any.</summary>
    public static CanvasPageKey? Pressed(string key, ShortcutModifiers held)
    {
        if (ShellShortcuts.NextPage.Matches(key, held)) return CanvasPageKey.TurnNext;
        if (ShellShortcuts.PreviousPage.Matches(key, held)) return CanvasPageKey.TurnPrevious;
        return held != ShortcutModifiers.Control ? null : key switch
        {
            "Home" => CanvasPageKey.First,
            "Up" => CanvasPageKey.Previous,
            "Down" => CanvasPageKey.Next,
            "End" => CanvasPageKey.Last,
            _ => null,
        };
    }
}
