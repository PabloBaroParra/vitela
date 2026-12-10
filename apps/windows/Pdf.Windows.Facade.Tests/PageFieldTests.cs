using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

/// <summary>
/// The toolbar's page number field and zoom presets (GTK #733
/// <c>page_field.rs</c>, <c>editor_toolbar.rs</c>): Enter on a page that
/// exists goes there and hands the focus to the canvas, anything else puts
/// the current page back and keeps the field for another try, Escape puts it
/// back and leaves, a scroll never overwrites a number being typed, and the
/// zoom percentage offers Fit width, Fit page and fixed sizes.
/// </summary>
internal static class PageFieldTests
{
    public static Task RunAsync()
    {
        ParsesOnlyAPageOfThisDocument();
        ShowsTheOneBasedNumber();
        EnterOnAPageGoesThereAndLeavesForTheCanvas();
        EnterOnAnythingElsePutsTheCurrentPageBackAndStays();
        EscapePutsTheCurrentPageBackAndLeaves();
        AScrollNeverOverwritesANumberBeingTyped();
        AScrollUpdatesAnUntouchedFocusedField();
        LeavingTheFieldEndsTheTyping();
        TheZoomPresetsAreFitWidthFitPageAndFixedSizes();
        CtrlLIsListedAndNamedInBothLanguages();
        TheFocusedCanvasKeepsTheToolbarPageKeys();
        return Task.CompletedTask;
    }

    private static void Equal<T>(T expected, T actual, string message)
    {
        if (!EqualityComparer<T>.Default.Equals(expected, actual))
            throw new InvalidOperationException($"{message}: expected {expected}, got {actual}");
    }

    private static void ParsesOnlyAPageOfThisDocument()
    {
        Equal<int?>(0, PageFieldInput.Parse("1", 12), "the first page");
        Equal<int?>(11, PageFieldInput.Parse("12", 12), "the last page");
        Equal<int?>(4, PageFieldInput.Parse("  5 ", 12), "surrounding blanks are allowed");
        Equal<int?>(4, PageFieldInput.Parse("05", 12), "a leading zero is still page 5");
        Equal<int?>(null, PageFieldInput.Parse("0", 12), "page 0 does not exist");
        Equal<int?>(null, PageFieldInput.Parse("13", 12), "past the last page");
        Equal<int?>(null, PageFieldInput.Parse("-1", 12), "a negative number");
        Equal<int?>(null, PageFieldInput.Parse("+3", 12), "a sign is not a page number");
        Equal<int?>(null, PageFieldInput.Parse("2.0", 12), "a fraction");
        Equal<int?>(null, PageFieldInput.Parse("abc", 12), "not a number");
        Equal<int?>(null, PageFieldInput.Parse("", 12), "empty");
        Equal<int?>(null, PageFieldInput.Parse(null, 12), "no text");
        Equal<int?>(null, PageFieldInput.Parse("1", 0), "a document without pages");
        Equal<int?>(null, PageFieldInput.Parse("99999999999999999999", 12), "a number past int");
        Equal<int?>(null, PageFieldInput.Parse("١", 12), "only ASCII digits");
    }

    private static void ShowsTheOneBasedNumber()
    {
        Equal("1", PageFieldInput.Display(0), "index 0");
        Equal("1234", PageFieldInput.Display(1233), "no group separator");
    }

    private static void EnterOnAPageGoesThereAndLeavesForTheCanvas()
    {
        var field = new PageFieldInput();
        field.Focus(true);
        var outcome = field.Commit("7", pageCount: 12, currentIndex: 2);
        Equal<int?>(6, outcome.GoTo, "goes to page 7");
        Equal("7", outcome.Text, "shows the page it went to");
        Equal(true, outcome.ToCanvas, "hands the focus to the canvas");
    }

    private static void EnterOnAnythingElsePutsTheCurrentPageBackAndStays()
    {
        foreach (var typed in new[] { "0", "13", "x", "" })
        {
            var field = new PageFieldInput();
            field.Focus(true);
            var outcome = field.Commit(typed, pageCount: 12, currentIndex: 2);
            Equal<int?>(null, outcome.GoTo, $"\"{typed}\" goes nowhere");
            Equal("3", outcome.Text, $"\"{typed}\" puts the current page back");
            Equal(false, outcome.ToCanvas, $"\"{typed}\" keeps the field for another try");
        }
    }

    private static void EscapePutsTheCurrentPageBackAndLeaves()
    {
        var field = new PageFieldInput();
        field.Focus(true);
        var outcome = field.Cancel(currentIndex: 4);
        Equal<int?>(null, outcome.GoTo, "Escape goes nowhere");
        Equal("5", outcome.Text, "Escape puts the current page back");
        Equal(true, outcome.ToCanvas, "Escape hands the focus to the canvas");
    }

    private static void AScrollNeverOverwritesANumberBeingTyped()
    {
        var field = new PageFieldInput();
        Equal("3", field.Scrolled(2, currentText: ""), "an unfocused field shows the page");
        field.Focus(true);
        Equal<string?>(null, field.Scrolled(3, currentText: "1"), "a number being typed is kept");
        Equal<string?>(null, field.Scrolled(4, currentText: ""), "so is an emptied field");
        // Once the typing ends, the field shows the page the view is on.
        Equal("5", field.Cancel(currentIndex: 4).Text, "Escape writes the current page back");
        Equal("6", field.Scrolled(5, currentText: "5"), "and later scrolls show again");
    }

    private static void AScrollUpdatesAnUntouchedFocusedField()
    {
        var field = new PageFieldInput();
        Equal("3", field.Scrolled(2, currentText: ""), "page 3");
        field.Focus(true);
        Equal("4", field.Scrolled(3, currentText: "3"), "focused but not typed in: the field follows the view");
        Equal<string?>(null, field.Scrolled(3, currentText: "4"), "already showing it: nothing to write");
    }

    private static void LeavingTheFieldEndsTheTyping()
    {
        var field = new PageFieldInput();
        field.Scrolled(0, currentText: "");
        field.Focus(true);
        Equal<string?>(null, field.Scrolled(1, currentText: "9"), "typing");
        Equal("2", field.Left(currentIndex: 1), "leaving puts the current page back");
        Equal("3", field.Scrolled(2, currentText: "2"), "and scrolls show again");
    }

    private static void TheZoomPresetsAreFitWidthFitPageAndFixedSizes()
    {
        Equal("fit-width, fit-page, 50, 75, 100, 125, 150, 200, 300, 400",
            string.Join(", ", ZoomPresets.All.Select(preset => preset.Id)), "menu order");
        Equal(ZoomSetting.FitWidth, ZoomPresets.All[0].Zoom, "Fit width");
        Equal(ZoomSetting.FitPage, ZoomPresets.All[1].Zoom, "Fit page");
        foreach (var preset in ZoomPresets.All.Skip(2))
            Equal(ZoomSetting.Custom(int.Parse(preset.Id) / 100.0), preset.Zoom, $"{preset.Id}%");
        Equal("Fit width", ZoomPresets.Label(ZoomPresets.All[0]), "fit label");
        Equal("150%", ZoomPresets.Label(ZoomPresets.All[6]), "percent label");
        using (I18n.Speak(Language.Spanish))
            Equal("Ajustar a la página", ZoomPresets.Label(ZoomPresets.All[1]), "Spanish fit label");
    }

    private static void CtrlLIsListedAndNamedInBothLanguages()
    {
        Equal("Ctrl+L", ShellShortcuts.PageField.Label, "the page field's key");
        Equal("Ctrl+G", ShellShortcuts.GoToPage.Label, "Ctrl+G keeps the Go to page dialog");
        Equal(true, ShellShortcuts.All.Contains(ShellShortcuts.PageField), "a window accelerator");
        Equal(true, ShellShortcuts.HomeCard.Contains(ShellShortcuts.PageField), "on Home's shortcut card");
        Equal(ShellShortcuts.PageField, PaletteCatalog.Entries.Single(entry => entry.Command == PaletteCommand.PageField).Shortcut, "on its palette row");
        Equal("Type a page number", I18n.T(ShellShortcuts.PageField.MessageId), "English");
        Equal("of 12", I18n.T("editor-page-of", ("total", 12)), "English total");
        using (I18n.Speak(Language.Spanish))
        {
            Equal("Escribir un número de página", I18n.T(ShellShortcuts.PageField.MessageId), "Spanish");
            Equal("de 12", I18n.T("editor-page-of", ("total", 12)), "Spanish total");
        }
    }

    /// <summary>
    /// Enter in the page field hands the focus to the page view, whose
    /// scroller would otherwise take Ctrl+Home/End/Up/Down for itself before
    /// the toolbar's accelerators see them.
    /// </summary>
    private static void TheFocusedCanvasKeepsTheToolbarPageKeys()
    {
        var ctrl = ShortcutModifiers.Control;
        Equal<CanvasPageKey?>(CanvasPageKey.First, CanvasPageKeys.Pressed("Home", ctrl), "Ctrl+Home");
        Equal<CanvasPageKey?>(CanvasPageKey.Previous, CanvasPageKeys.Pressed("Up", ctrl), "Ctrl+Up");
        Equal<CanvasPageKey?>(CanvasPageKey.Next, CanvasPageKeys.Pressed("Down", ctrl), "Ctrl+Down");
        Equal<CanvasPageKey?>(CanvasPageKey.Last, CanvasPageKeys.Pressed("End", ctrl), "Ctrl+End");
        Equal<CanvasPageKey?>(null, CanvasPageKeys.Pressed("Down", ShortcutModifiers.None), "a bare arrow still scrolls");
        Equal<CanvasPageKey?>(null, CanvasPageKeys.Pressed("End", ctrl | ShortcutModifiers.Shift), "Ctrl+Shift+End");
        Equal<CanvasPageKey?>(null, CanvasPageKeys.Pressed("PageDown", ctrl), "Ctrl+PageDown");
        // The keys are the toolbar buttons' accelerators in MainWindow.xaml.
        var xaml = File.ReadAllText(FindRepoFile("apps", "windows", "Pdf.Windows", "MainWindow.xaml"));
        foreach (var key in new[] { "Home", "Up", "Down", "End" })
            Equal(true, xaml.Contains($"<KeyboardAccelerator Key=\"{key}\" Modifiers=\"Control\" />"), $"Ctrl+{key} is a toolbar accelerator");
    }

    private static string FindRepoFile(params string[] parts)
    {
        for (var directory = new DirectoryInfo(AppContext.BaseDirectory); directory is not null; directory = directory.Parent)
        {
            var candidate = Path.Combine([directory.FullName, .. parts]);
            if (File.Exists(candidate)) return candidate;
        }
        throw new FileNotFoundException(string.Join('/', parts));
    }
}
