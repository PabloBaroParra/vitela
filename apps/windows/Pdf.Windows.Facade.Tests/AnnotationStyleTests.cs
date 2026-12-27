using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>Opacity, stroke width and dash of the selected annotation (GTK #821 to #832).</summary>
internal static class AnnotationStyleTests
{
    public static async Task RunAsync()
    {
        AnnotationStyle line = new(100, new(1, DashPattern.Solid)), markup = new(100, null);
        Check(line.WithStroke(stroke => stroke with { WidthPt = 4 }) == new AnnotationStyle(100, new(4, DashPattern.Solid)), "only the width changes");
        Check(markup.WithStroke(stroke => stroke with { WidthPt = 4 }) is null, "text markup has no line");
        Check(AnnotationStyles.Alpha(220, null) == 220 && AnnotationStyles.Alpha(220, line) == 220 && AnnotationStyles.Alpha(220, line with { OpacityPercent = 50 }) == 110, "opacity scales what an opaque mark is drawn at");
        var wide = new AnnotationStyle(100, new(4, DashPattern.Dotted));
        Check(AnnotationStyles.Thickness(wide, 2, selected: false) == 8 && AnnotationStyles.Thickness(wide, 2, selected: true) == 9, "the width follows the zoom");
        Check(AnnotationStyles.Thickness(line, 0.25, selected: false) == 1 && AnnotationStyles.Thickness(null, 0.25, selected: false) == 1, "a thin line stays visible");
        Check(AnnotationStyles.DashUnits(line) is null && AnnotationStyles.DashUnits(wide)!.SequenceEqual([1.0, 2.0]), "dash lengths");

        var tools = new DrawingStyles();
        Check(tools.For(AnnotationKind.Ink) == line && tools.For(AnnotationKind.Shape) == line, "tools draw 1 pt, opaque and solid, as before");
        Check(tools.Set(AnnotationKind.Ink, wide) && tools.For(AnnotationKind.Ink) == wide && tools.For(AnnotationKind.Shape) == line, "each tool keeps its own style");
        Check(tools.For(null) is null && tools.For(AnnotationKind.Highlight) is null && !tools.Set(AnnotationKind.Highlight, wide), "only drawing tools have one");

        var core = new FakeCore();
        using var facade = new PdfDocumentFacade(core, new RecordingLogger());
        var session = (await facade.OpenAsync(new DocumentSource("style.pdf", [1]))).Value!;
        core.LastDocument!.TrackAnnotationHistory = true;
        core.LastDocument.Annotations.Add(new(7, 0, PdfCoreAnnotationKind.Shape, new(10, 20, 30, 40), new(1, 2, 3), [], Style: line));
        async Task<Annotation> Current() => (await facade.AnnotationStateAsync(session.SessionId)).Value!.Annotations.Single();
        var before = await Current();
        Check(before.Style == line, "the shell sees the style");
        Check((await facade.SetAnnotationStyleAsync(session.SessionId, before, wide)).IsSuccess && (await Current()).Style == wide, "the style reaches the core");
        Check(!(await facade.SetAnnotationStyleAsync(session.SessionId, before, line)).IsSuccess && (await Current()).Style == wide, "a stale target is refused");
        Check((await facade.SetAnnotationStyleAsync(session.SessionId, await Current(), wide)).IsSuccess, "the same style is no error");
        await facade.UndoAsync(session.SessionId);
        Check((await Current()).Style == line, "one undo step, and none for the same style");
        core.LastDocument.EditingAllowed = false;
        Check(!(await facade.SetAnnotationStyleAsync(session.SessionId, before, wide)).IsSuccess, "a document that refuses annotations");
    }

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }
}
