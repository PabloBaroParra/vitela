using Pdf.Windows.Localization;

namespace Pdf.Windows.Viewer;

/// <summary>
/// The canvas pages for the keyboard and a screen reader (GTK #739): each
/// page is a group named "Page N of M"; one page at a time is the canvas's
/// Tab stop — the one on screen, or the focused one while it holds the focus
/// — so Tab enters the document where the user is reading and leaves it with
/// the next press, whatever the page count; and Alt+Page Down / Alt+Page Up
/// turn to the next or previous page and give it the focus.
/// </summary>
internal static class CanvasPages
{
    /// <summary>The accessible name of page <paramref name="index"/> (zero-based) of <paramref name="count"/>.</summary>
    public static string Name(int index, int count) =>
        I18n.T("canvas-page-name", ("page", index + 1), ("total", count));

    /// <summary>
    /// The page that is the canvas's single Tab stop: the focused page while
    /// it is still in the document, otherwise the current page, clamped to
    /// the document. None for a document with no pages.
    /// </summary>
    public static int? TabStop(int current, int? focused, int count)
    {
        if (count <= 0) return null;
        if (focused is { } page && page >= 0 && page < count) return page;
        return Math.Clamp(current, 0, count - 1);
    }

    /// <summary>
    /// The page a turn starts from: the focused page while it is on screen —
    /// the view cannot always bring the last pages to its top, and the first
    /// page on screen would then send the focus backwards — otherwise the
    /// first page on screen.
    /// </summary>
    public static int TurnFrom(int? focused, int firstVisible, int lastVisible) =>
        focused is { } page && page >= firstVisible && page <= lastVisible ? page : firstVisible;

    /// <summary>
    /// The page a turn from <paramref name="from"/> of <paramref name="count"/>
    /// lands on: the one after or before it, or <paramref name="from"/> itself
    /// at either end, where the key still lands the focus on a page. None for
    /// a key that is not a turn, and for a document with no pages.
    /// </summary>
    public static int? Neighbour(CanvasPageKey key, int from, int count)
    {
        if (count <= 0) return null;
        var page = Math.Clamp(from, 0, count - 1);
        return key switch
        {
            CanvasPageKey.TurnNext => Math.Min(page + 1, count - 1),
            CanvasPageKey.TurnPrevious => Math.Max(page - 1, 0),
            _ => null,
        };
    }
}
