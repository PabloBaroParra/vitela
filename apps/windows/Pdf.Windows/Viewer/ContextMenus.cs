using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>
/// One entry of a right-click menu (GTK #735 <c>context_menu.rs</c>): its
/// label, whether it may run now, the function the matching button or
/// shortcut already runs, and the key that does the same, if any. An entry
/// that is not allowed now is shown disabled, never left out.
/// </summary>
internal sealed record ContextMenuEntry(string Label, bool Enabled, Action Run, string? Shortcut = null)
{
    /// <summary>The colour the entry stands for, shown beside its label.</summary>
    public AnnotationColor? Color { get; init; }

    /// <summary>Why it is disabled, for a screen reader: a disabled entry shows no tooltip.</summary>
    public string? Reason { get; init; }

    /// <summary>The sections of the submenu it opens instead of running anything, or null.</summary>
    public IReadOnlyList<IReadOnlyList<ContextMenuEntry>>? Submenu { get; init; }
}

/// <summary>How a menu's sections become rows: one separator between non-empty sections, none at either end.</summary>
internal static class ContextMenuLayout
{
    /// <summary>The rows to show, a null row standing for a separator.</summary>
    public static IReadOnlyList<ContextMenuEntry?> Rows(IEnumerable<IReadOnlyList<ContextMenuEntry>> sections)
    {
        var rows = new List<ContextMenuEntry?>();
        foreach (var section in sections)
        {
            if (section.Count == 0) continue;
            if (rows.Count > 0) rows.Add(null);
            rows.AddRange(section);
        }
        return rows;
    }
}

/// <summary>
/// Which of the selected annotation's entries may run (GTK
/// <c>annotations/menu.rs</c>). A lock leaves only Unlock, and only a
/// comment's thread takes replies and locks.
/// </summary>
internal readonly record struct AnnotationMenuEntries(bool Edit, bool Change, bool Reply, bool Lock)
{
    /// <param name="ready">Whether annotations may be edited now at all.</param>
    /// <param name="textBox">Whether it is a text box, which Edit retypes in its own dialog.</param>
    /// <param name="thread">The comment thread the annotation starts, if any.</param>
    public static AnnotationMenuEntries For(bool ready, bool textBox, CommentThread? thread)
    {
        var change = ready && thread?.Locked != true;
        return new(change && (textBox || thread?.TextEditable == true), change, change && thread is not null, ready && thread is not null);
    }
}

/// <summary>Which of a tab menu's entries may run (GTK <c>tabs/menu.rs</c>).</summary>
internal readonly record struct TabMenuEntries(bool Save, bool Close, bool CloseOthers, bool ShowKeys);

/// <summary>A tab's menu: Save, Close, Close other tabs.</summary>
internal static class TabMenu
{
    /// <summary>
    /// Save is for a tab with unsaved changes, Close other tabs for a tab with
    /// company. The keys are named only on the active tab's menu: Ctrl+S and
    /// Ctrl+W act on the document on screen, so beside a background tab they
    /// would name a key that does something else.
    /// </summary>
    public static TabMenuEntries For(bool active, bool dirty, int tabCount) =>
        new(Save: dirty, Close: true, CloseOthers: tabCount > 1, ShowKeys: active);

    /// <summary>The tabs Close other tabs closes, in strip order: every one but <paramref name="keep"/>.</summary>
    public static IReadOnlyList<TabId> OthersToClose(IReadOnlyList<TabId> strip, TabId keep) =>
        strip.Where(id => id != keep).ToList();
}

/// <summary>Which of an Organize page card's menu entries may run.</summary>
internal readonly record struct OrganizePageMenuEntries(bool MoveEarlier, bool MoveLater, bool Rotate, bool Delete);

/// <summary>
/// A page card's menu (GTK <c>organize/grid/menu.rs</c>): a move one place
/// earlier or later — the Alt+Left / Alt+Right move — then the card's own
/// rotate left, rotate right and delete.
/// </summary>
internal static class OrganizePageMenu
{
    /// <summary>
    /// Every entry waits for a ready grid (no edit in flight, the snapshot
    /// current); a move is also disabled at the end of the list it would pass.
    /// </summary>
    public static OrganizePageMenuEntries For(bool ready, int index, int count)
    {
        var present = ready && index >= 0 && index < count;
        return new(
            MoveEarlier: present && OrganizePageSteps.Destination(PageStep.Earlier, index, count) is not null,
            MoveLater: present && OrganizePageSteps.Destination(PageStep.Later, index, count) is not null,
            Rotate: present,
            Delete: present);
    }
}

/// <summary>Which of an Organize block card's menu entries may run.</summary>
internal readonly record struct OrganizeBlockMenuEntries(bool MoveUp, bool MoveDown, bool Rotate, bool Delete);

/// <summary>
/// A block card's menu in the Documents view (GTK <c>organize/documents/menu.rs</c>):
/// the five controls of its row as named entries.
/// </summary>
internal static class OrganizeBlockMenu
{
    /// <summary>Disabled where the row's own button is: the first block cannot move up, the last cannot move down.</summary>
    public static OrganizeBlockMenuEntries For(bool ready, int position, int count)
    {
        var present = ready && position >= 0 && position < count;
        return new(
            MoveUp: present && position > 0,
            MoveDown: present && position + 1 < count,
            Rotate: present,
            Delete: present);
    }
}

/// <summary>What a canvas menu is about.</summary>
internal enum CanvasMenuKind { Annotation, Page }

/// <summary>A canvas menu's subject: the annotation selected on a page, or the page itself.</summary>
internal readonly record struct CanvasMenuTarget(CanvasMenuKind Kind, int PageIndex);

/// <summary>
/// The page canvas's menu (GTK <c>page_menu.rs</c>): the annotation under
/// the pointer's — Edit text, Restyle, Delete — or the page's own: Copy, the
/// two quarter-turns of that page, Export as images, Organize pages.
/// </summary>
internal static class CanvasMenu
{
    /// <summary>The page a keyboard menu is about: the one with selected text while it is on screen, else the first on screen.</summary>
    public static int KeyboardPage(int? selectedTextPage, int firstVisible, int lastVisible) =>
        selectedTextPage is { } page && page >= firstVisible && page <= lastVisible ? page : firstVisible;

    /// <summary>
    /// The menu a request opens. From the pointer (<paramref name="pointerPage"/>
    /// set) it is about the page under it, or the annotation there; from the
    /// keyboard it is about the selected annotation, or else the current page.
    /// Content and forms editing own the page, so no annotation is picked
    /// while they are on (<paramref name="annotationsPicked"/> false).
    /// </summary>
    /// <param name="onAnnotation">From the pointer: an annotation is under it. From the keyboard: one is selected.</param>
    public static CanvasMenuTarget? Resolve(int? pointerPage, bool onAnnotation, bool annotationsPicked, int currentPage, int pageCount)
    {
        if (pageCount <= 0) return null;
        var page = pointerPage ?? Math.Clamp(currentPage, 0, pageCount - 1);
        if (page < 0 || page >= pageCount) return null;
        return new(onAnnotation && annotationsPicked ? CanvasMenuKind.Annotation : CanvasMenuKind.Page, page);
    }

    /// <summary>
    /// Whether Ctrl+C would copy something now, asked ahead of time: the
    /// content selection in Edit content, otherwise selected page text in a
    /// document that lets its text be extracted.
    /// </summary>
    public static bool CanCopy(bool contentSelected, bool textSelected, bool textExtractionAllowed) =>
        contentSelected || (textSelected && textExtractionAllowed);

    /// <summary>
    /// Whether one page may be turned from the canvas: what opening Organize
    /// needs (GTK <c>page_turn_refusal</c>) — an idle document with pages
    /// whose content may be edited. The core still answers for the turn itself.
    /// </summary>
    public static bool CanTurnPage(bool idle, bool hasPages, bool contentEditingAllowed) =>
        idle && hasPages && PaletteCatalog.OrganizeOpenRefusal(contentEditingAllowed) is null;
}
