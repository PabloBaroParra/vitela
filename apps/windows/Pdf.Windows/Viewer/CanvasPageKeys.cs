namespace Pdf.Windows.Viewer;

/// <summary>A toolbar page jump.</summary>
internal enum CanvasPageKey { First, Previous, Next, Last }

/// <summary>
/// The toolbar's page keys — Ctrl+Home, Ctrl+Up, Ctrl+Down, Ctrl+End, the
/// First/Previous/Next/Last page buttons' accelerators — as the focused page
/// view answers them. A focused scroller handles those keys itself before any
/// accelerator sees them (a line of scrolling, or nothing), so the page view
/// maps them to the buttons' own jumps instead.
/// </summary>
internal static class CanvasPageKeys
{
    /// <summary>The jump <paramref name="key"/> held with exactly <paramref name="held"/> asks for, if any.</summary>
    public static CanvasPageKey? Pressed(string key, ShortcutModifiers held) => held != ShortcutModifiers.Control ? null : key switch
    {
        "Home" => CanvasPageKey.First,
        "Up" => CanvasPageKey.Previous,
        "Down" => CanvasPageKey.Next,
        "End" => CanvasPageKey.Last,
        _ => null,
    };
}
