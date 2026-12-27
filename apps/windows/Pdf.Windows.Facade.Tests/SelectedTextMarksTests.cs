using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>Where the actions on selected text land (GTK #766, #862, #864).</summary>
internal static class SelectedTextMarksTests
{
    private static readonly AnnotationRect Line = new(100, 500, 200, 12);

    public static Task RunAsync()
    {
        var letter = new PageDimensions(612, 792, PageRotation.None);
        Equal(new(300, 492, 20, 20), SelectedTextMarks.NoteAfter(Line, letter), "a note hangs from the line's top-right corner");
        Equal(new(592, 772, 20, 20), SelectedTextMarks.NoteAfter(new(400, 785, 210, 12), letter), "and stays on the page at its top right");
        Equal(new(300, 0, 20, 20), SelectedTextMarks.NoteAfter(new(100, 2, 200, 12), letter), "and at its bottom");
        // Drawn 792 x 612: the page itself is still 612 wide and 792 tall.
        Equal(new(300, 692, 20, 20), SelectedTextMarks.NoteAfter(new(100, 700, 200, 12), new(792, 612, PageRotation.Clockwise90)), "a turned page keeps its own space");
        Equal(new(632, 492, 20, 20), SelectedTextMarks.NoteAfter(new(500, 500, 200, 12), new(612, 792, PageRotation.None, 40, 30)), "a page box that starts elsewhere");

        Equal(new AnnotationPoint(101, 506), SelectedTextMarks.Start(Line), "just inside the first character");
        Equal(new AnnotationPoint(100.5, 506), SelectedTextMarks.Start(Line with { Width = 1 }), "never past a narrow one");

        Equal(Line with { Height = 1.5 }, SelectedTextMarks.Painted(AnnotationKind.Underline, Line), "an underline runs along the bottom");
        Equal(new(100, 505.25, 200, 1.5), SelectedTextMarks.Painted(AnnotationKind.Strikeout, Line), "a strikeout through the middle");
        Equal(Line, SelectedTextMarks.Painted(AnnotationKind.Highlight, Line), "a highlight covers the line");
        Equal(Line with { Height = 1 }, SelectedTextMarks.Painted(AnnotationKind.Underline, Line with { Height = 1 }), "a thin rule keeps its height");
        return Task.CompletedTask;
    }

    private static void Equal<T>(T expected, T actual, string message)
    {
        if (!EqualityComparer<T>.Default.Equals(expected, actual))
            throw new InvalidOperationException($"{message}: expected {expected}, got {actual}");
    }
}
