using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>The words and keys of Bring forward and its kin (GTK #935).</summary>
internal static class SelectionOrderTests
{
    public static async Task RunAsync()
    {
        var core = new FakeCore();
        var facade = new PdfDocumentFacade(core, new RecordingLogger());
        var session = (await facade.OpenAsync(new DocumentSource("shapes.pdf", [1]))).Value!.SessionId;
        var moved = await facade.RestackAnnotationAsync(session, 7, ContentRestack.ToBack);
        Check(moved is { IsSuccess: true, Value: { Refusal: null, State: not null } } && core.AnnotationRestacks.Single() == (7, ContentRestack.ToBack), "an annotation is sent back");
        core.AnnotationRestackRefusal = AnnotationRestackRefusal.FromFile;
        var refused = await facade.RestackAnnotationAsync(session, 7, ContentRestack.Forward);
        Check(refused is { IsSuccess: true, Value: { Refusal: AnnotationRestackRefusal.FromFile, State: null } }, "its refusal is an answer");
        Check(Enum.GetValues<AnnotationRestackRefusal>().Select(SelectionOrder.RefusalKey).Distinct().Count() == 8, "each refusal has its text");

        var ways = Enum.GetValues<ContentRestack>();
        var refusals = Enum.GetValues<ContentRestackRefusal>();
        Check(ways.Select(SelectionOrder.Shortcut).Distinct().Count() == ways.Length, "each way has a key of its own");
        Check(ways.Select(SelectionOrder.LabelKey).Concat(ways.Select(SelectionOrder.DoneKey)).Concat(refusals.Select(refusal => SelectionOrder.RefusalKey(refusal))).Distinct().Count() == 2 * ways.Length + refusals.Length, "no two share a text");

        Check(SelectionOrder.ShortcutLabel(ContentRestack.Forward, key => key == 221 ? ']' : '[') == "Ctrl+]", "US forward");
        Check(SelectionOrder.ShortcutLabel(ContentRestack.ToBack, key => key == 221 ? ']' : '[') == "Ctrl+Shift+[", "US to back");
        Check(SelectionOrder.ShortcutLabel(ContentRestack.Forward, key => key == 221 ? '\u00A1' : '\'') == "Ctrl+\u00A1", "a Spanish keyboard prints another character there");
        Check(SelectionOrder.ShortcutLabel(ContentRestack.Forward, _ => '\0') is null, "a key that prints nothing is not named");
    }

    private static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
}
