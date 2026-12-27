namespace Pdf.Windows.Viewer;

/// <summary>
/// The modifier keys of a shortcut, with <c>VirtualKeyModifiers</c>' names
/// and values, so the shell converts with a cast and the facade suite
/// compares against <c>MainWindow.xaml</c>'s <c>Modifiers</c> by name.
/// </summary>
[Flags]
internal enum ShortcutModifiers { None = 0, Control = 1, Menu = 2, Shift = 4, Windows = 8 }

/// <summary>One shell keyboard shortcut: modifiers plus a key.</summary>
/// <param name="Name">What the shortcut does, as Home's shortcut card names it in English.</param>
/// <param name="Key">The <c>VirtualKey</c> name: a letter bound in <c>MainWindow.xaml</c>, or an arrow a control answers.</param>
/// <param name="MessageId">The en.ftl/es.ftl message Home's card shows for <paramref name="Name"/>.</param>
/// <param name="Modifiers">The modifiers held with <paramref name="Key"/>.</param>
internal sealed record ShellShortcut(string Name, string Key, string MessageId, ShortcutModifiers Modifiers = ShortcutModifiers.Control)
{
    /// <summary>The text the user reads, e.g. "Ctrl+O" or "Alt+Left".</summary>
    public string Label => string.Join('+', ModifierLabels().Append(KeyLabel));

    /// <summary>The key as printed: <c>VirtualKey</c>'s run-together page keys get their space back.</summary>
    private string KeyLabel => Key switch
    {
        "PageDown" => "Page Down",
        "PageUp" => "Page Up",
        _ => Key,
    };

    /// <summary>Whether <paramref name="key"/> pressed with exactly <paramref name="held"/> is this shortcut.</summary>
    public bool Matches(string key, ShortcutModifiers held) => key == Key && held == Modifiers;

    private IEnumerable<string> ModifierLabels()
    {
        if (Modifiers.HasFlag(ShortcutModifiers.Control)) yield return "Ctrl";
        if (Modifiers.HasFlag(ShortcutModifiers.Menu)) yield return "Alt";
        if (Modifiers.HasFlag(ShortcutModifiers.Shift)) yield return "Shift";
        if (Modifiers.HasFlag(ShortcutModifiers.Windows)) yield return "Win";
    }
}

/// <summary>
/// The window shortcuts, written down once (B27 decision 7). The command
/// palette's rows and Home's shortcut card both print these, and the facade
/// suite checks that every one is bound as a <c>KeyboardAccelerator</c> in
/// <c>MainWindow.xaml</c>, so the key the user reads is the key the window
/// listens for.
/// </summary>
internal static class ShellShortcuts
{
    public static readonly ShellShortcut Open = new("Open PDF…", "O", "home-shortcut-open");
    public static readonly ShellShortcut New = new("New", "N", "home-shortcut-new");
    public static readonly ShellShortcut Save = new("Save", "S", "home-shortcut-save");
    public static readonly ShellShortcut Find = new("Find", "F", "home-shortcut-find");
    public static readonly ShellShortcut Print = new("Print", "P", "home-shortcut-print");
    public static readonly ShellShortcut Undo = new("Undo", "Z", "editor-undo");
    public static readonly ShellShortcut Redo = new("Redo", "Y", "editor-redo");
    /// <summary>The go-to-page dialog, bound on the toolbar's Go to page button.</summary>
    public static readonly ShellShortcut GoToPage = new("Go to page", "G", "editor-go-to-page");
    /// <summary>
    /// Selects the toolbar's page number field (GTK #733, Evince's key), so the
    /// first digit typed replaces the current page's number.
    /// </summary>
    public static readonly ShellShortcut PageField = new("Type a page number", "L", "shortcuts-page-field");
    /// <summary>Takes every annotation off the pages, or puts them back (GTK #904).</summary>
    public static readonly ShellShortcut ShowAnnotations = new("Show or hide annotations", "H", "shortcuts-show-annotations", ShortcutModifiers.Control | ShortcutModifiers.Shift);
    /// <summary>Opens the command palette (B27), which reaches every other command.</summary>
    public static readonly ShellShortcut CommandPalette = new("Command palette", "K", "home-shortcut-command-palette");

    /// <summary>The window's accelerators.</summary>
    public static readonly IReadOnlyList<ShellShortcut> All = [Open, New, Save, Find, Print, Undo, Redo, GoToPage, PageField, ShowAnnotations, CommandPalette];

    /// <summary>Moves the focused Organize page card one place earlier (GTK #738).</summary>
    public static readonly ShellShortcut MovePageEarlier = new("Move the page earlier in Organize", "Left", "shortcuts-move-page-earlier", ShortcutModifiers.Menu);
    /// <summary>Moves the focused Organize page card one place later.</summary>
    public static readonly ShellShortcut MovePageLater = new("Move the page later in Organize", "Right", "shortcuts-move-page-later", ShortcutModifiers.Menu);

    /// <summary>
    /// The keys a focused Organize page card answers itself, through the
    /// grid's own key handler rather than a window accelerator.
    /// </summary>
    public static readonly IReadOnlyList<ShellShortcut> OrganizePageCard = [MovePageEarlier, MovePageLater];

    /// <summary>Turns to the next page and gives it the focus (GTK #739).</summary>
    public static readonly ShellShortcut NextPage = new("Go to the next page", "PageDown", "shortcuts-next-page", ShortcutModifiers.Menu);
    /// <summary>Turns to the previous page and gives it the focus.</summary>
    public static readonly ShellShortcut PreviousPage = new("Go to the previous page", "PageUp", "shortcuts-previous-page", ShortcutModifiers.Menu);

    /// <summary>
    /// The page turns the focused canvas answers itself, through the page
    /// view's own key handler rather than a window accelerator.
    /// </summary>
    public static readonly IReadOnlyList<ShellShortcut> CanvasPage = [NextPage, PreviousPage];

    /// <summary>
    /// The rows of Home's shortcut card, in order: the five file and search
    /// keys the card always listed, plus Ctrl+K for the command palette,
    /// which reaches everything else (GTK T-232), plus Ctrl+L for the page
    /// number field (GTK #733), plus the Organize page moves no menu shows
    /// (GTK #738), plus the canvas's page turns (GTK #739) and Show annotations
    /// (GTK #904).
    /// </summary>
    public static readonly IReadOnlyList<ShellShortcut> HomeCard = [Open, New, Save, Find, Print, CommandPalette, PageField, MovePageEarlier, MovePageLater, NextPage, PreviousPage, ShowAnnotations];
}
