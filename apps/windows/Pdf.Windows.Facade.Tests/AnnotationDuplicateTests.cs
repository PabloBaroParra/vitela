using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

internal static class AnnotationDuplicateTests
{
    public static Task RunAsync()
    {
        AnnotationRect box = new(100, 200, 50, 20);
        foreach (var (rotation, dx, dy) in new[]
        {
            (PageRotation.None, 10.0, -10.0), (PageRotation.Clockwise90, 10.0, 10.0),
            (PageRotation.Clockwise180, -10.0, 10.0), (PageRotation.Clockwise270, -10.0, -10.0),
        })
        {
            // Dimensions are as drawn, so a quarter turn swaps them.
            var turned = rotation is PageRotation.Clockwise90 or PageRotation.Clockwise270;
            var page = turned ? new PageDimensions(842, 595, rotation) : new PageDimensions(595, 842, rotation);
            Check(AnnotationDuplicate.Offset(box, page) == (dx, dy), $"right and down as drawn at {rotation}");
        }

        PageDimensions upright = new(595, 842, PageRotation.None), moved = new(595, 842, PageRotation.None, 1000, 2000), sideways = new(842, 595, PageRotation.Clockwise90);
        Check(AnnotationDuplicate.Offset(new(541, 4, 50, 20), upright) == (4, -4), "a copy stops at the edge");
        Check(AnnotationDuplicate.Offset(new(545, 0, 50, 20), upright) == (0, 0), "in the corner it lands on its original");
        Check(AnnotationDuplicate.Offset(new(1100, 2005, 50, 20), moved) == (10, -5), "the page need not start at 0,0");
        Check(AnnotationDuplicate.Offset(new(541, 815, 50, 20), sideways) == (4, 7), "the edges are those of the unturned page");
        Check(AnnotationDuplicate.Offset(new(-20, -30, 700, 900), upright) == (20, 30), "a box bigger than the page goes to its corner");
        return Task.CompletedTask;
    }

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }
}
