using System.Globalization;
using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>What carries a comment, with the kinds a reader would not tell apart folded together.</summary>
internal enum CommentKind { Note, Highlight, Underline, Strikeout, Ink, Shape, FreeText, Stamp, Other }

internal enum CommentFacetGroup { Author, Page, Color, Kind }

/// <summary>
/// One value the filter can pick. <paramref name="Value"/> is, by group, the
/// author's name (null for none), the page index, an
/// <see cref="AnnotationColor"/> or a <see cref="CommentKind"/>.
/// </summary>
internal sealed record CommentFacet(CommentFacetGroup Group, object? Value);

/// <summary>
/// The filter over the comment cards (GTK #908). A thread stays when it has,
/// in every group with something picked, any of the values picked there.
/// </summary>
internal static class CommentFilter
{
    public static CommentKind KindOf(string subtype) => subtype switch
    {
        "Text" => CommentKind.Note,
        "Highlight" => CommentKind.Highlight,
        "Underline" or "Squiggly" => CommentKind.Underline,
        "StrikeOut" => CommentKind.Strikeout,
        "Ink" => CommentKind.Ink,
        "Square" or "Circle" or "Line" or "Polygon" or "PolyLine" => CommentKind.Shape,
        "FreeText" => CommentKind.FreeText,
        "Stamp" => CommentKind.Stamp,
        _ => CommentKind.Other,
    };

    /// <summary>The message that names a kind.</summary>
    public static string LabelKey(CommentKind kind) => kind switch
    {
        CommentKind.Note => "comments-kind-note",
        CommentKind.Highlight => "comments-kind-highlight",
        CommentKind.Underline => "comments-kind-underline",
        CommentKind.Strikeout => "comments-kind-strikeout",
        CommentKind.Ink => "comments-kind-ink",
        CommentKind.Shape => "comments-kind-shape",
        CommentKind.FreeText => "comments-kind-free-text",
        CommentKind.Stamp => "comments-kind-stamp",
        _ => "comments-kind-other",
    };

    /// <summary>A thread's values; its replies' authors count as its own.</summary>
    public static IEnumerable<CommentFacet> Of(CommentThread thread)
    {
        foreach (var comment in thread.Replies.Prepend(thread.Root)) yield return new(CommentFacetGroup.Author, comment.Author);
        yield return new(CommentFacetGroup.Page, thread.Root.PageIndex);
        if (thread.Color is { } color) yield return new(CommentFacetGroup.Color, color);
        yield return new(CommentFacetGroup.Kind, KindOf(thread.Subtype));
    }

    public static bool Keeps(IReadOnlySet<CommentFacet> picked, CommentThread thread)
    {
        var values = Of(thread).ToHashSet();
        return picked.GroupBy(facet => facet.Group).All(group => group.Any(values.Contains));
    }

    /// <summary>
    /// What the filter offers for these threads, in order: authors by name
    /// with "no author" last, pages, colours by hue with the greys first, kinds.
    /// </summary>
    public static IReadOnlyList<CommentFacet> Offered(IEnumerable<CommentThread> threads) =>
        [.. threads.SelectMany(Of).Distinct().OrderBy(facet => facet.Group).ThenBy(facet => facet.Value is null).ThenBy(Order, StringComparer.Ordinal)];

    private static string Order(CommentFacet facet) => facet.Value switch
    {
        string author => PaletteMatcher.Normalize(author) + "\n" + author,
        uint page => page.ToString("D10", CultureInfo.InvariantCulture),
        AnnotationColor color => ColorOrder(color),
        CommentKind kind => ((int)kind).ToString("D2", CultureInfo.InvariantCulture),
        _ => "",
    };

    private static string ColorOrder(AnnotationColor color)
    {
        var drawn = System.Drawing.Color.FromArgb(color.R, color.G, color.B);
        return string.Create(CultureInfo.InvariantCulture, $"{(drawn.GetSaturation() > 0 ? 1 : 0)}{(int)Math.Round(drawn.GetHue()) % 360:D3}{(int)(drawn.GetBrightness() * 1000):D4}{color.R:D3}{color.G:D3}{color.B:D3}");
    }
}
