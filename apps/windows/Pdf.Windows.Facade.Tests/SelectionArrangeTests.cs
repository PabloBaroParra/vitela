using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>Aligning, centering, spacing and matching a selection (GTK #887, #889, #892, #894), as the reader sees the page.</summary>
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
                var (start, end) = horizontal ? (AlignEdge.Left, AlignEdge.Right) : (AlignEdge.Top, AlignEdge.Bottom);
                // One item more, so two of them move; the overlapping pair gets equal overlaps too.
                foreach (var spread in new[] { [.. items, new(120, 130, 5, 5)], new AnnotationRect[] { new(50, 50, 60, 60), new(52, 52, 60, 60), new(70, 70, 60, 60) } })
                {
                    var even = SelectionArrange.Distributed(spread, horizontal, rotation)!;
                    var seen = even.OrderBy(item => Edge(item, start)).ToArray();
                    var gaps = seen.Zip(seen.Skip(1), (a, b) => Edge(b, start) - Edge(a, end)).ToArray();
                    Check(gaps.All(gap => Math.Abs(gap - gaps[0]) < 1e-9), $"{rotation} horizontal {horizontal} gaps {string.Join("; ", gaps)}");
                    var before = spread.OrderBy(item => Edge(item, start)).ToArray();
                    Check(before.Select(item => Array.IndexOf(spread, item)).SequenceEqual(seen.Select(item => even.ToList().IndexOf(item))), $"{rotation} horizontal {horizontal} changed the order");
                    Check(even.Contains(before[0]) && even.Contains(before[^1]), $"{rotation} the outermost moved");
                    Check(even.Zip(spread).All(pair => pair.First.X == pair.Second.X || pair.First.Y == pair.Second.Y), $"{rotation} spaced along two axes");
                    Check(SelectionArrange.Distributed(even, horizontal, rotation) is null, "spaced twice moves nothing");
                }

                // The rule has no thickness to match along one axis, and takes the length along the other.
                AnnotationRect[] shapes = [items[0], items[1], new(20, 30, 90, 0)];
                var largest = SelectionArrange.LargestSide(shapes, horizontal, rotation)!.Value;
                Check(largest == shapes.Max(item => Edge(item, end) - Edge(item, start)), $"{rotation} largest {largest}");
                foreach (var shape in shapes)
                {
                    var matched = SelectionArrange.Matched(shape, largest, horizontal, rotation);
                    var flat = Edge(shape, end) == Edge(shape, start);
                    Check(flat ? matched == shape : Math.Abs(Edge(matched, end) - Edge(matched, start) - largest) < 1e-9, $"{rotation} matched {matched}");
                    Check(Math.Abs(Edge(matched, AlignEdge.Left) - Edge(shape, AlignEdge.Left)) < 1e-9 && Math.Abs(Edge(matched, AlignEdge.Top) - Edge(shape, AlignEdge.Top)) < 1e-9, $"{rotation} the corner moved");
                }
                Check(SelectionArrange.LargestSide([items[0], shapes[2] with { Width = 0 }], horizontal, rotation) is null, "one item has nothing to match");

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
