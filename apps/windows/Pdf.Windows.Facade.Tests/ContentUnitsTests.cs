using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>A group is one item to Align and Distribute, and Match size leaves it as it is (GTK #940).</summary>
internal static class ContentUnitsTests
{
    private const PageRotation Upright = PageRotation.None;

    private static PdfCoreContentPath Shape(ulong id, double left, double width) => new(id, 0, new PdfCoreRect(left, 10 * id, width, 10), PdfCorePathPaint.Stroke);

    public static async Task RunAsync()
    {
        var core = new FakeCore
        {
            // The group: a text and shape 1. Loose: shapes 2 to 4.
            PageTextRuns = [new(1, 0, new PdfCoreRect(20, 100, 30, 12), "F1", PdfCoreFontKind.Standard14, "In")],
            PagePaths = [Shape(1, 0, 10), Shape(2, 200, 40), Shape(3, 60, 20), Shape(4, 300, 100)],
            PageGroups = [new([1], [], [1])],
        };
        using var facade = new PdfDocumentFacade(core, new RecordingLogger());
        var session = (await facade.OpenAsync(new DocumentSource("shapes.pdf", [1]))).Value!.SessionId;
        var content = (await facade.PageContentAsync(session, 0)).Value!;
        var group = content.Groups.Single();
        ContentSelection With(params int[] paths) => paths.Aggregate(group, (held, at) => held.Toggle(content.Paths[at]));
        static string Lefts(IReadOnlyList<AnnotationRect>? boxes) => boxes is null ? "null" : string.Join(" ", boxes.Select(box => box.X));

        var alone = new ContentUnits(group, content.Groups);
        Check(alone.Count == 1 && alone.AlignRefusalKey == "group-align-needs-items", "a lone group has nothing to line up with");
        Check(new ContentUnits(group, []).AlignRefusalKey is null, "its two items had");

        var pair = new ContentUnits(With(1), content.Groups);
        Check(pair.Count == 2 && pair.AlignRefusalKey is null && pair.DistributeRefusalKey == "group-distribute-needs-items", "a group and a shape are two items");
        // Boxes go text, then shapes: the text stays 20 to the right of its shape.
        Check(Lefts(pair.Placed(boxes => SelectionArrange.Aligned(boxes, AlignEdge.Right, Upright))) == "210 190 200", $"{Lefts(pair.Placed(boxes => SelectionArrange.Aligned(boxes, AlignEdge.Right, Upright)))}");
        var left = pair.Placed(boxes => SelectionArrange.Aligned(boxes, AlignEdge.Left, Upright))!;
        Check(Lefts(left) == "20 0 0" && left[0].Y == 100 && left[2].Width == 40, "only the shape moves, along one axis");
        Check(new ContentUnits(With(), content.Groups).Placed(_ => null) is null, "in place already");

        // From 0 to 240: 50, 20 and 40 wide leave two gaps of 65.
        var three = new ContentUnits(With(1, 2), content.Groups);
        Check(three.DistributeRefusalKey is null && Lefts(three.Placed(boxes => SelectionArrange.Distributed(boxes, horizontal: true, Upright))) == "20 0 200 115", "a group is spaced as one");

        Check(!three.IsLoose(0) && !three.IsLoose(1) && three.IsLoose(2), "what is grouped is not resized");
        Check(SelectionArrange.LargestSide(new ContentUnits(With(1, 2), content.Groups).Resizable, width: true, Upright) == 40, "the widest loose shape");
        Check(SelectionArrange.LargestSide(pair.Resizable, width: true, Upright) is null, "one loose shape has nothing to match");
        await ADrawingOfManyShapesAsync();
    }

    /// <summary>The position card asks this at every step of a drag: going over all the items for each of them would not end.</summary>
    private static async Task ADrawingOfManyShapesAsync()
    {
        const int count = 200_000;
        var core = new FakeCore
        {
            PagePaths = [.. Enumerable.Range(0, count).Select(at => new PdfCoreContentPath((ulong)at, 0, new PdfCoreRect(at, 0, 1, 1), PdfCorePathPaint.Fill))],
            PageGroups = [new([], [], [0, count - 1])],
        };
        using var facade = new PdfDocumentFacade(core, new RecordingLogger());
        var session = (await facade.OpenAsync(new DocumentSource("drawing.pdf", [1]))).Value!.SessionId;
        var content = (await facade.PageContentAsync(session, 0)).Value!;
        var all = ContentSelection.Gather(content, new AnnotationRect(0, 0, count, 1), block => block.Bounds);
        var work = Task.Run(() => (Loose: new ContentUnits(all, []).Count, Grouped: new ContentUnits(all, content.Groups).Count));
        Check(await Task.WhenAny(work, Task.Delay(TimeSpan.FromSeconds(60))) == work, "it takes one pass");
        Check(await work == (count, count - 1), "the first and the last are one item");
    }

    private static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
}
