using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>Aligning and centering a selection (GTK #887, #889), as the reader sees the page.</summary>
internal static class SelectionArrangeTests
{
    public static Task RunAsync()
    {
        AnnotationRect[] items = [new(110, 220, 40, 30), new(170, 120, 10, 60), new(100.0 / 3, 250, 20, 20)];
        foreach (var rotation in Enum.GetValues<PageRotation>())
        {
            var quarter = rotation is PageRotation.Clockwise90 or PageRotation.Clockwise270;
            var page = quarter ? new PageDimensions(300, 200, rotation, 10, 20) : new PageDimensions(200, 300, rotation, 10, 20);
            double Edge(AnnotationRect box, AlignEdge edge)
            {
                var seen = BoxFrame.Shown(box, page);
                return edge switch
                {
                    AlignEdge.Left => seen.Left,
                    AlignEdge.Center => seen.Left + seen.Width / 2,
                    AlignEdge.Right => seen.Left + seen.Width,
                    AlignEdge.Top => seen.Top,
                    AlignEdge.Middle => seen.Top + seen.Height / 2,
                    _ => seen.Top + seen.Height,
                };
            }

            foreach (var edge in Enum.GetValues<AlignEdge>())
            {
                var edges = items.Select(item => Edge(item, edge)).ToArray();
                var middle = edge is AlignEdge.Center
                    ? (items.Min(item => Edge(item, AlignEdge.Left)) + items.Max(item => Edge(item, AlignEdge.Right))) / 2
                    : (items.Min(item => Edge(item, AlignEdge.Top)) + items.Max(item => Edge(item, AlignEdge.Bottom))) / 2;
                var wanted = edge switch { AlignEdge.Left or AlignEdge.Top => edges.Min(), AlignEdge.Right or AlignEdge.Bottom => edges.Max(), _ => middle };
                var aligned = SelectionArrange.Aligned(items, edge, rotation)!;
                Check(aligned.All(item => Math.Abs(Edge(item, edge) - wanted) < 1e-9), $"{rotation} {edge}: {string.Join("; ", aligned)}");
                Check(aligned.Zip(items).All(pair => pair.First.Width == pair.Second.Width && pair.First.Height == pair.Second.Height
                    && (pair.First.X == pair.Second.X || pair.First.Y == pair.Second.Y)), $"{rotation} {edge} moves along two axes");
                Check(SelectionArrange.Aligned(aligned, edge, rotation) is null, $"{rotation} {edge} twice moves nothing");
            }

            foreach (var horizontal in new[] { true, false })
            {
                var centered = SelectionArrange.Centered(items[0], horizontal, page)!;
                var (at, side) = horizontal ? (Edge(centered, AlignEdge.Center), page.WidthPt) : (Edge(centered, AlignEdge.Middle), page.HeightPt);
                Check(Math.Abs(at - side / 2) < 1e-9 && (centered.X == items[0].X || centered.Y == items[0].Y), $"{rotation} horizontal {horizontal}: {centered}");
                Check(SelectionArrange.Centered(centered, horizontal, page) is null, "centered twice moves nothing");
            }
        }
        return Task.CompletedTask;
    }

    private static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
}
