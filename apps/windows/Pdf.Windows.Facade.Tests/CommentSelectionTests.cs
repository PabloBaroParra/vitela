using Pdf.Windows.Facade;

internal static class CommentSelectionTests
{
    public static Task RunAsync()
    {
        var rect = new AnnotationRect(10, 10, 40, 20);
        var note = new Annotation(7, 0, AnnotationKind.TextNote, rect, null, [], "Session note");
        var state = new AnnotationState("session", [note], EditingAllowed: true, CanUndo: false, CanRedo: false);
        Comment Make(ulong? id) => new(0, rect, "Text", null, null, id);

        Check(state.SelectionFor(Make(7)) == 7, "a session note's comment selects the note");
        Check(state.SelectionFor(Make(42)) is null, "a comment the file carried has an id but nothing on the canvas to select");
        Check(state.SelectionFor(Make(null)) is null, "a read-only comment selects nothing");
        return Task.CompletedTask;
    }

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }
}
