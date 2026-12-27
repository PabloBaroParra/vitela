using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

/// <summary>
/// The right-click menus (GTK #735 <c>context_menu.rs</c>, #738 page moves):
/// which entries a tab, a page card, a block card and the page canvas offer,
/// which of them are greyed out right now, and what the canvas menu is about.
/// An entry that is not allowed is disabled, never left out.
/// </summary>
internal static class ContextMenuTests
{
    public static Task RunAsync()
    {
        SectionsAreSeparatedAndEmptyOnesVanish();
        ATabMenuSavesOnlyADirtyTabAndClosesOthersOnlyWithOthers();
        CloseOtherTabsClosesEveryOtherTabInStripOrder();
        APageCardMenuMovesWithinTheListAndWaitsForTheGrid();
        ABlockCardMenuMovesWithinTheListAndWaitsForTheList();
        TheCanvasMenuIsTheAnnotationsOrThePagesUnderThePointer();
        TheKeyboardCanvasMenuIsAboutTheSelectedAnnotationOrTheCurrentPage();
        AKeyboardMenuIsAboutAPageOnScreen();
        CopyIsOfferedOnlyWhenACopyWouldCopySomething();
        AWholePageTurnNeedsAnIdleDocumentOrganizeWouldOpen();
        TheNewLabelsSpeakBothLanguages();
        return Task.CompletedTask;
    }

    private static void Equal<T>(T expected, T actual, string message)
    {
        if (!EqualityComparer<T>.Default.Equals(expected, actual))
            throw new InvalidOperationException($"{message}: expected {expected}, got {actual}");
    }

    private static ContextMenuEntry Entry(string label, bool enabled = true) => new(label, enabled, () => { });

    private static void SectionsAreSeparatedAndEmptyOnesVanish()
    {
        var rows = ContextMenuLayout.Rows([[Entry("a"), Entry("b")], [], [Entry("c")], []]);
        Equal("a,b,-,c", string.Join(",", rows.Select(row => row?.Label ?? "-")), "one separator between non-empty sections, none at the ends");
        Equal(0, ContextMenuLayout.Rows([[], []]).Count, "no entries, no rows");
        var disabled = ContextMenuLayout.Rows([[Entry("x", enabled: false)]]);
        Equal(1, disabled.Count, "a disabled entry is still listed");
        Equal(false, disabled[0]!.Enabled, "and stays disabled");
    }

    private static void ATabMenuSavesOnlyADirtyTabAndClosesOthersOnlyWithOthers()
    {
        var clean = TabMenu.For(active: true, dirty: false, tabCount: 2);
        Equal(false, clean.Save, "a clean tab has nothing to save");
        Equal(true, clean.Close, "every tab can be closed");
        Equal(true, clean.CloseOthers, "two tabs: there is another to close");
        Equal(true, clean.ShowKeys, "the active tab's menu names Ctrl+S and Ctrl+W");
        var alone = TabMenu.For(active: true, dirty: true, tabCount: 1);
        Equal(true, alone.Save, "a dirty tab can be saved");
        Equal(false, alone.CloseOthers, "the only tab has no others");
        Equal(false, TabMenu.For(active: false, dirty: true, tabCount: 3).ShowKeys,
            "a background tab's menu names no key: the keys act on the tab on screen");
    }

    private static void CloseOtherTabsClosesEveryOtherTabInStripOrder()
    {
        TabId a = new(1), b = new(2), c = new(3), d = new(4);
        Equal("1,3,4", string.Join(",", TabMenu.OthersToClose([a, b, c, d], keep: b).Select(id => id.Value)), "strip order, without the kept tab");
        Equal(0, TabMenu.OthersToClose([b], keep: b).Count, "nothing beside the only tab");
        Equal("1,2", string.Join(",", TabMenu.OthersToClose([a, b], keep: c).Select(id => id.Value)), "a tab already gone keeps nothing");
    }

    private static void APageCardMenuMovesWithinTheListAndWaitsForTheGrid()
    {
        var first = OrganizePageMenu.For(ready: true, index: 0, count: 3);
        Equal(false, first.MoveEarlier, "the first page cannot move earlier");
        Equal(true, first.MoveLater, "the first page can move later");
        Equal(true, first.Rotate, "turns while the grid is ready");
        Equal(true, first.Delete, "delete while the grid is ready");
        var last = OrganizePageMenu.For(ready: true, index: 2, count: 3);
        Equal(true, last.MoveEarlier, "the last page can move earlier");
        Equal(false, last.MoveLater, "the last page cannot move later");
        var busy = OrganizePageMenu.For(ready: false, index: 1, count: 3);
        Equal(false, busy.MoveEarlier || busy.MoveLater || busy.Rotate || busy.Delete, "nothing while the grid is busy or stale");
        var gone = OrganizePageMenu.For(ready: true, index: -1, count: 3);
        Equal(false, gone.MoveEarlier || gone.MoveLater || gone.Rotate || gone.Delete, "a card no longer in the grid");
    }

    private static void ABlockCardMenuMovesWithinTheListAndWaitsForTheList()
    {
        var top = OrganizeBlockMenu.For(ready: true, position: 0, count: 2);
        Equal(false, top.MoveUp, "the first block cannot move up");
        Equal(true, top.MoveDown, "the first of two can move down");
        Equal(true, top.Rotate && top.Delete, "turn and delete while ready");
        var bottom = OrganizeBlockMenu.For(ready: true, position: 1, count: 2);
        Equal(true, bottom.MoveUp, "the last block can move up");
        Equal(false, bottom.MoveDown, "the last block cannot move down");
        var busy = OrganizeBlockMenu.For(ready: false, position: 0, count: 2);
        Equal(false, busy.MoveUp || busy.MoveDown || busy.Rotate || busy.Delete, "nothing while busy");
    }

    private static void TheCanvasMenuIsTheAnnotationsOrThePagesUnderThePointer()
    {
        Equal(new CanvasMenuTarget(CanvasMenuKind.Annotation, 2),
            CanvasMenu.Resolve(pointerPage: 2, onAnnotation: true, annotationsPicked: true, currentPage: 0, pageCount: 4),
            "a right-click on an annotation is the annotation's menu");
        Equal(new CanvasMenuTarget(CanvasMenuKind.Page, 2),
            CanvasMenu.Resolve(pointerPage: 2, onAnnotation: false, annotationsPicked: true, currentPage: 0, pageCount: 4),
            "elsewhere on a page it is that page's, not the current page's");
        Equal(new CanvasMenuTarget(CanvasMenuKind.Page, 3),
            CanvasMenu.Resolve(pointerPage: 3, onAnnotation: true, annotationsPicked: false, currentPage: 0, pageCount: 4),
            "content and forms editing own the page: no annotation is picked there");
        Equal(null, CanvasMenu.Resolve(pointerPage: 4, onAnnotation: false, annotationsPicked: true, currentPage: 0, pageCount: 4),
            "a page that is not in the document");
        Equal(null, CanvasMenu.Resolve(pointerPage: null, onAnnotation: false, annotationsPicked: true, currentPage: 0, pageCount: 0),
            "no pages, no menu");
    }

    private static void TheKeyboardCanvasMenuIsAboutTheSelectedAnnotationOrTheCurrentPage()
    {
        Equal(new CanvasMenuTarget(CanvasMenuKind.Page, 1),
            CanvasMenu.Resolve(pointerPage: null, onAnnotation: false, annotationsPicked: true, currentPage: 1, pageCount: 4),
            "Shift+F10 is the current page's menu");
        Equal(new CanvasMenuTarget(CanvasMenuKind.Annotation, 1),
            CanvasMenu.Resolve(pointerPage: null, onAnnotation: true, annotationsPicked: true, currentPage: 1, pageCount: 4),
            "with an annotation selected it is the annotation's");
        Equal(new CanvasMenuTarget(CanvasMenuKind.Page, 3),
            CanvasMenu.Resolve(pointerPage: null, onAnnotation: false, annotationsPicked: true, currentPage: 9, pageCount: 4),
            "a current page past the end is the last page");
    }

    private static void AKeyboardMenuIsAboutAPageOnScreen()
    {
        Equal(4, CanvasMenu.KeyboardPage(selectedTextPage: 4, firstVisible: 3, lastVisible: 5), "selected text on screen");
        Equal(3, CanvasMenu.KeyboardPage(selectedTextPage: 0, firstVisible: 3, lastVisible: 5), "never a page scrolled away");
        Equal(3, CanvasMenu.KeyboardPage(selectedTextPage: null, firstVisible: 3, lastVisible: 5), "nothing selected");
    }

    private static void CopyIsOfferedOnlyWhenACopyWouldCopySomething()
    {
        Equal(true, CanvasMenu.CanCopy(contentSelected: true, textSelected: false, textExtractionAllowed: false),
            "a content selection in Edit content copies as Ctrl+C does");
        Equal(true, CanvasMenu.CanCopy(contentSelected: false, textSelected: true, textExtractionAllowed: true), "selected page text");
        Equal(false, CanvasMenu.CanCopy(contentSelected: false, textSelected: true, textExtractionAllowed: false),
            "a document that forbids extracting its text");
        Equal(false, CanvasMenu.CanCopy(contentSelected: false, textSelected: false, textExtractionAllowed: true), "nothing selected");
    }

    private static void AWholePageTurnNeedsAnIdleDocumentOrganizeWouldOpen()
    {
        Equal(true, CanvasMenu.CanTurnPage(idle: true, hasPages: true, contentEditingAllowed: true), "an idle editable document");
        Equal(false, CanvasMenu.CanTurnPage(idle: false, hasPages: true, contentEditingAllowed: true), "busy or a dialog open");
        Equal(false, CanvasMenu.CanTurnPage(idle: true, hasPages: false, contentEditingAllowed: true), "no page to turn");
        Equal(false, CanvasMenu.CanTurnPage(idle: true, hasPages: true, contentEditingAllowed: false),
            "what opening Organize refuses, a page turn refuses too");
    }

    private static void TheNewLabelsSpeakBothLanguages()
    {
        Equal("Close other tabs", I18n.T("tabs-menu-close-others"), "English tab entry");
        Equal("Export as images…", I18n.T("page-menu-export-images"), "English page entry");
        using (I18n.Speak(Language.Spanish))
        {
            Equal("Cerrar las demás pestañas", I18n.T("tabs-menu-close-others"), "Spanish tab entry");
            Equal("Subir", I18n.T("organize-menu-move-up"), "Spanish block entry");
            Equal("Organizar páginas", I18n.T("page-menu-organize"), "Spanish page entry");
        }
    }
}
