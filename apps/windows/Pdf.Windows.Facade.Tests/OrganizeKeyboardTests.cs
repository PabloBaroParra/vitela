using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

/// <summary>
/// Moving an Organize page card one place without dragging it (GTK #738
/// <c>organize/grid/nudge.rs</c>): Alt+Left / Alt+Right on the focused card
/// run the "Move page earlier/later" entries' move, never past either end,
/// and Home's shortcut card lists the two keys.
/// </summary>
internal static class OrganizeKeyboardTests
{
    public static Task RunAsync()
    {
        APageMovesOnePlaceAndNeverPastEitherEnd();
        AltAndAnArrowIsAStepAndNothingElseIs();
        TheShortcutCardListsTheMoveKeys();
        return Task.CompletedTask;
    }

    private static void Equal<T>(T expected, T actual, string message)
    {
        if (!EqualityComparer<T>.Default.Equals(expected, actual))
            throw new InvalidOperationException($"{message}: expected {expected}, got {actual}");
    }

    private static void APageMovesOnePlaceAndNeverPastEitherEnd()
    {
        Equal(1, OrganizePageSteps.Destination(PageStep.Earlier, from: 2, count: 3), "earlier");
        Equal(2, OrganizePageSteps.Destination(PageStep.Later, from: 1, count: 3), "later");
        Equal(null, OrganizePageSteps.Destination(PageStep.Earlier, from: 0, count: 3), "first page");
        Equal(null, OrganizePageSteps.Destination(PageStep.Later, from: 2, count: 3), "last page");
        Equal(null, OrganizePageSteps.Destination(PageStep.Later, from: 0, count: 1), "a single page");
        Equal(null, OrganizePageSteps.Destination(PageStep.Earlier, from: -1, count: 3), "a card no longer in the grid");
        Equal(null, OrganizePageSteps.Destination(PageStep.Later, from: 3, count: 3), "a stale position");
    }

    private static void AltAndAnArrowIsAStepAndNothingElseIs()
    {
        var alt = ShortcutModifiers.Menu;
        Equal(PageStep.Earlier, OrganizePageSteps.Pressed("Left", alt), "Alt+Left");
        Equal(PageStep.Later, OrganizePageSteps.Pressed("Right", alt), "Alt+Right");
        Equal(null, OrganizePageSteps.Pressed("Left", ShortcutModifiers.None), "a bare arrow moves the focus, not the page");
        Equal(null, OrganizePageSteps.Pressed("Left", alt | ShortcutModifiers.Shift), "Alt+Shift+Left");
        Equal(null, OrganizePageSteps.Pressed("Right", ShortcutModifiers.Control), "Ctrl+Right");
        Equal(null, OrganizePageSteps.Pressed("Up", alt), "Alt+Up");
    }

    /// <summary>The keys the grid answers are the keys Home's card prints, named in both languages.</summary>
    private static void TheShortcutCardListsTheMoveKeys()
    {
        Equal("Alt+Left", ShellShortcuts.MovePageEarlier.Label, "earlier label");
        Equal("Alt+Right", ShellShortcuts.MovePageLater.Label, "later label");
        Equal(true, ShellShortcuts.HomeCard.Contains(ShellShortcuts.MovePageEarlier), "the card lists Alt+Left");
        Equal(true, ShellShortcuts.HomeCard.Contains(ShellShortcuts.MovePageLater), "the card lists Alt+Right");
        foreach (var shortcut in ShellShortcuts.HomeCard)
            Equal(shortcut.Name, I18n.T(shortcut.MessageId), $"{shortcut.Label} names itself as its message does");
        using (I18n.Speak(Language.Spanish))
            Equal("Mover la página antes en Organizar", I18n.T(ShellShortcuts.MovePageEarlier.MessageId), "Spanish row");
    }
}
