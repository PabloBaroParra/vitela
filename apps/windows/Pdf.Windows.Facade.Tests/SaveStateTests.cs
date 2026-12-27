using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

/// <summary>
/// The status bar's save state (GTK #900) and the rule under it: undoing every
/// edit since the file was opened makes the document clean again, but never
/// after a save, whose file holds edits the history still can undo, and never
/// for a restored copy, whose file never held its work.
/// </summary>
internal static class SaveStateTests
{
    public static async Task RunAsync()
    {
        MapsEveryState();
        ReadsInBothLanguages();
        await UndoBackToTheFileIsCleanAndRedoIsNotAsync();
        await UndoPastASaveStaysUnsavedAsync();
        await ARestoredCopyStaysUnsavedAsync();
        await AnotherWriteToTheFileIsUnsavedUntilSavedAsync();
    }

    private static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }

    private static void MapsEveryState()
    {
        Check(SaveStates.Of(hasFile: true, unsaved: false, writing: false) == SaveState.Saved, "a clean file is saved");
        Check(SaveStates.Of(hasFile: false, unsaved: false, writing: false) == SaveState.NotSavedYet, "a clean blank is not saved yet");
        foreach (var hasFile in new[] { true, false })
        {
            Check(SaveStates.Of(hasFile, unsaved: true, writing: false) == SaveState.Unsaved, "changes are unsaved with or without a file");
            foreach (var unsaved in new[] { true, false })
                Check(SaveStates.Of(hasFile, unsaved, writing: true) == SaveState.Saving, "a write outranks every other state");
        }
    }

    private static void ReadsInBothLanguages()
    {
        static string All() => string.Join("|", Enum.GetValues<SaveState>().Select(state => I18n.T(state.Key())));
        Check(All() == "Saved|Unsaved changes|Saving…|Not saved yet", $"English: {All()}");
        using var spanish = I18n.Speak(Language.Spanish);
        Check(All() == "Guardado|Cambios sin guardar|Guardando…|Sin guardar aún", $"Spanish: {All()}");
    }

    private static PdfDocumentFacade Shell() => new(new FakeCore(), new RecordingLogger(), conservativeLifecycle: true);

    private static async Task<bool> UnsavedAsync(PdfDocumentFacade facade, string session) =>
        (await facade.HasUnsavedChangesAsync(session)).Value;

    private static async Task HighlightAsync(PdfDocumentFacade facade, string session) =>
        Check((await facade.EditAnnotationAsync(session, new PdfCoreEdit.Add(PdfCoreAnnotationKind.Highlight,
            0, new PdfCoreRect(10, 20, 30, 40), new PdfCoreColor(255, 220, 0)))).IsSuccess, "record an edit");

    private static async Task UndoBackToTheFileIsCleanAndRedoIsNotAsync()
    {
        using var facade = Shell();
        var session = (await facade.OpenAsync(new DocumentSource("a.pdf", [1]))).Value!.SessionId;
        await HighlightAsync(facade, session);
        Check(await UnsavedAsync(facade, session), "an edit is unsaved");
        Check(!(await facade.UndoAsync(session)).Value!.CanUndo, "nothing is left to undo");
        Check(!await UnsavedAsync(facade, session), "the document is its file again");
        Check((await facade.RedoAsync(session)).IsSuccess && await UnsavedAsync(facade, session), "redo is unsaved again");
    }

    private static async Task UndoPastASaveStaysUnsavedAsync()
    {
        using var facade = Shell();
        var session = (await facade.OpenAsync(new DocumentSource("a.pdf", [1]))).Value!.SessionId;
        await HighlightAsync(facade, session);
        Check((await facade.SaveToDestinationAsync(session, _ => Task.CompletedTask)).IsSuccess, "save");
        Check(!await UnsavedAsync(facade, session), "a save is clean");
        Check(!(await facade.UndoAsync(session)).Value!.CanUndo, "the saved edit can still be undone");
        Check(await UnsavedAsync(facade, session), "the file holds the edit that was just undone");
    }

    private static async Task ARestoredCopyStaysUnsavedAsync()
    {
        using var facade = Shell();
        var session = (await facade.OpenRecoveredAsync(new DocumentSource("a.pdf", [1]), breaksSignatures: false)).Result.Value!.SessionId;
        Check(await UnsavedAsync(facade, session), "a restored copy is unsaved with nothing to undo");
        await HighlightAsync(facade, session);
        Check((await facade.UndoAsync(session)).IsSuccess && await UnsavedAsync(facade, session), "however far back it is undone");
    }

    /// <summary>Another copy written over the document's file leaves it unsaved, edited, undone or untouched, until it is saved.</summary>
    private static async Task AnotherWriteToTheFileIsUnsavedUntilSavedAsync()
    {
        using var facade = Shell();
        var session = (await facade.OpenAsync(new DocumentSource("a.pdf", [1]))).Value!.SessionId;
        facade.OwnFileReplaced("another session");
        Check(!await UnsavedAsync(facade, session), "another session's file is not this one's");
        facade.OwnFileReplaced(session);
        Check(await UnsavedAsync(facade, session), "an untouched document differs from its replaced file");
        await HighlightAsync(facade, session);
        Check((await facade.UndoAsync(session)).IsSuccess && await UnsavedAsync(facade, session), "undoing does not bring the file back");
        Check((await facade.SaveToDestinationAsync(session, _ => Task.CompletedTask)).IsSuccess && !await UnsavedAsync(facade, session), "a save does");
    }
}
