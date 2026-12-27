using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>
/// Where the actions on selected text land (GTK #766, #862, #864), from the
/// selection's line rects in PDF page space, y growing upward.
/// </summary>
internal static class SelectedTextMarks
{
    /// <summary>The side of a note left on selected text: enough to see and to grab.</summary>
    public const double NoteSidePt = 20;

    /// <summary>How thick an underline or a strikeout is painted, at most.</summary>
    public const double RulePt = 1.5;

    /// <summary>A note's rect after <paramref name="line"/>: top-left on its top-right corner, slid back inside the page.</summary>
    public static AnnotationRect NoteAfter(AnnotationRect line, PageDimensions page)
    {
        var (width, height) = FreeTextInput.UnrotatedPageSize(page);
        var x = Math.Min(line.X + line.Width, page.OriginXPt + width - NoteSidePt);
        var y = Math.Min(line.Y + line.Height, page.OriginYPt + height) - NoteSidePt;
        return new(Math.Max(x, page.OriginXPt), Math.Max(y, page.OriginYPt), NoteSidePt, NoteSidePt);
    }

    /// <summary>A point just inside the first character of <paramref name="line"/>, where Edit text opens.</summary>
    public static AnnotationPoint Start(AnnotationRect line) =>
        new(line.X + Math.Min(line.Width / 2, 1), line.Y + line.Height / 2);

    /// <summary>
    /// The part of a mark's rect that is painted: an underline runs along its
    /// bottom and a strikeout through its middle, however tall the line of text
    /// is. Every other kind fills its rect.
    /// </summary>
    public static AnnotationRect Painted(AnnotationKind kind, AnnotationRect rect)
    {
        var height = Math.Min(rect.Height, RulePt);
        return kind switch
        {
            AnnotationKind.Underline => rect with { Height = height },
            AnnotationKind.Strikeout => rect with { Y = rect.Y + (rect.Height - height) / 2, Height = height },
            _ => rect,
        };
    }
}
