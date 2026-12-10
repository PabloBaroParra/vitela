namespace Pdf.Windows.Viewer;

/// <summary>One place in the page order.</summary>
internal enum PageStep { Earlier, Later }

/// <summary>
/// Moving an Organize page one place without dragging it (GTK #738
/// <c>organize/grid/nudge.rs</c>): the card's "Move page earlier/later"
/// entries and Alt+Left / Alt+Right on the focused card make the same move.
/// </summary>
internal static class OrganizePageSteps
{
    /// <summary>The step <paramref name="key"/> held with exactly <paramref name="held"/> asks for, if any.</summary>
    public static PageStep? Pressed(string key, ShortcutModifiers held) =>
        ShellShortcuts.MovePageEarlier.Matches(key, held) ? PageStep.Earlier
        : ShellShortcuts.MovePageLater.Matches(key, held) ? PageStep.Later
        : null;

    /// <summary>
    /// Where the page at <paramref name="from"/> of <paramref name="count"/>
    /// lands, or null when it is already at the end it would move past (or is
    /// not in the list at all).
    /// </summary>
    public static int? Destination(PageStep step, int from, int count)
    {
        if (from < 0 || from >= count) return null;
        var to = step == PageStep.Earlier ? from - 1 : from + 1;
        return to >= 0 && to < count ? to : null;
    }
}
