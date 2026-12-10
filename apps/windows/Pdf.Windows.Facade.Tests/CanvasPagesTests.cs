using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

/// <summary>
/// The canvas pages for the keyboard and a screen reader (GTK #739
/// <c>canvas_keys</c>, <c>document/page_column.rs</c>): each page is named
/// "Page N of M", the page on screen is the canvas's single Tab stop (a
/// focused page keeps it), and Alt+Page Down / Alt+Page Up turn to the next
/// or previous page, staying put at either end.
/// </summary>
internal static class CanvasPagesTests
{
    public static Task RunAsync()
    {
        EachPageIsNamedWithItsNumberAndTheTotal();
        TheCurrentPageIsTheOnlyTabStop();
        AFocusedPageKeepsTheTabStop();
        ATurnStartsFromTheFocusedPageWhileItIsOnScreen();
        TurningStepsOnePageAndStaysPutAtEitherEnd();
        AltPageDownAndUpTurnThePageAndNothingElseDoes();
        TheShortcutCardListsThePageTurns();
        return Task.CompletedTask;
    }

    private static void Equal<T>(T expected, T actual, string message)
    {
        if (!EqualityComparer<T>.Default.Equals(expected, actual))
            throw new InvalidOperationException($"{message}: expected {expected}, got {actual}");
    }

    private static void EachPageIsNamedWithItsNumberAndTheTotal()
    {
        Equal("Page 1 of 12", CanvasPages.Name(0, 12), "first page");
        Equal("Page 12 of 12", CanvasPages.Name(11, 12), "last page");
        Equal("Document pages", I18n.T("editor-pages-canvas"), "the canvas");
        using (I18n.Speak(Language.Spanish))
        {
            Equal("Página 3 de 12", CanvasPages.Name(2, 12), "Spanish page");
            Equal("Páginas del documento", I18n.T("editor-pages-canvas"), "Spanish canvas");
        }
    }

    private static void TheCurrentPageIsTheOnlyTabStop()
    {
        Equal<int?>(3, CanvasPages.TabStop(current: 3, focused: null, count: 10), "the page on screen");
        Equal<int?>(9, CanvasPages.TabStop(current: 14, focused: null, count: 10), "a stale page past the end");
        Equal<int?>(0, CanvasPages.TabStop(current: -1, focused: null, count: 10), "a stale negative page");
        Equal<int?>(null, CanvasPages.TabStop(current: 0, focused: null, count: 0), "no pages, no tab stop");
    }

    private static void AFocusedPageKeepsTheTabStop()
    {
        Equal<int?>(2, CanvasPages.TabStop(current: 5, focused: 2, count: 10), "scrolled away from the focused page");
        Equal<int?>(5, CanvasPages.TabStop(current: 5, focused: 12, count: 10), "a focused page no longer in the document");
    }

    /// <summary>
    /// The view cannot always bring the last pages to its top, so the first
    /// page on screen would send the focus backwards from a focused last page.
    /// </summary>
    private static void ATurnStartsFromTheFocusedPageWhileItIsOnScreen()
    {
        Equal(9, CanvasPages.TurnFrom(focused: 9, firstVisible: 8, lastVisible: 9), "the focused page on screen");
        Equal(4, CanvasPages.TurnFrom(focused: 1, firstVisible: 4, lastVisible: 5), "the focused page scrolled away");
        Equal(4, CanvasPages.TurnFrom(focused: null, firstVisible: 4, lastVisible: 5), "no focused page");
    }

    private static void TurningStepsOnePageAndStaysPutAtEitherEnd()
    {
        Equal<int?>(3, CanvasPages.Neighbour(CanvasPageKey.TurnNext, from: 2, count: 5), "next");
        Equal<int?>(1, CanvasPages.Neighbour(CanvasPageKey.TurnPrevious, from: 2, count: 5), "previous");
        Equal<int?>(4, CanvasPages.Neighbour(CanvasPageKey.TurnNext, from: 4, count: 5), "next on the last page");
        Equal<int?>(0, CanvasPages.Neighbour(CanvasPageKey.TurnPrevious, from: 0, count: 5), "previous on the first page");
        Equal<int?>(4, CanvasPages.Neighbour(CanvasPageKey.TurnNext, from: 9, count: 5), "a stale page");
        Equal<int?>(null, CanvasPages.Neighbour(CanvasPageKey.TurnNext, from: 0, count: 0), "no pages");
        Equal<int?>(null, CanvasPages.Neighbour(CanvasPageKey.Next, from: 0, count: 5), "a toolbar jump is not a turn");
    }

    private static void AltPageDownAndUpTurnThePageAndNothingElseDoes()
    {
        var alt = ShortcutModifiers.Menu;
        Equal<CanvasPageKey?>(CanvasPageKey.TurnNext, CanvasPageKeys.Pressed("PageDown", alt), "Alt+Page Down");
        Equal<CanvasPageKey?>(CanvasPageKey.TurnPrevious, CanvasPageKeys.Pressed("PageUp", alt), "Alt+Page Up");
        Equal<CanvasPageKey?>(null, CanvasPageKeys.Pressed("PageDown", ShortcutModifiers.None), "a bare Page Down still scrolls");
        Equal<CanvasPageKey?>(null, CanvasPageKeys.Pressed("PageDown", alt | ShortcutModifiers.Shift), "Alt+Shift+Page Down");
        Equal<CanvasPageKey?>(null, CanvasPageKeys.Pressed("Down", alt), "Alt+Down");
        Equal<CanvasPageKey?>(null, CanvasPageKeys.Pressed("Home", alt), "Alt+Home");
    }

    private static void TheShortcutCardListsThePageTurns()
    {
        Equal("Alt+Page Down", ShellShortcuts.NextPage.Label, "next label");
        Equal("Alt+Page Up", ShellShortcuts.PreviousPage.Label, "previous label");
        Equal(true, ShellShortcuts.HomeCard.Contains(ShellShortcuts.NextPage), "the card lists Alt+Page Down");
        Equal(true, ShellShortcuts.HomeCard.Contains(ShellShortcuts.PreviousPage), "the card lists Alt+Page Up");
        Equal("Go to the next page", I18n.T(ShellShortcuts.NextPage.MessageId), "English row");
        using (I18n.Speak(Language.Spanish))
        {
            Equal("Ir a la página siguiente", I18n.T(ShellShortcuts.NextPage.MessageId), "Spanish next row");
            Equal("Ir a la página anterior", I18n.T(ShellShortcuts.PreviousPage.MessageId), "Spanish previous row");
        }
    }
}
