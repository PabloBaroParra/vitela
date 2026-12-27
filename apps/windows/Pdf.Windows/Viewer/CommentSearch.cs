using System.Globalization;
using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>
/// Which threads a search leaves on screen (GTK #906): those holding every
/// word of the query, in any order, in the comment, its replies or their
/// authors. Case and accents do not count.
/// </summary>
internal static class CommentSearch
{
    /// <summary>What a thread is searched by: one field per line, so a word never matches across two.</summary>
    public static string Haystack(CommentThread thread) =>
        PaletteMatcher.Normalize(WithoutMarks(string.Join('\n', thread.Replies.Prepend(thread.Root).SelectMany(comment => new[] { comment.Author ?? "", comment.Contents }))));

    /// <summary>Whether <paramref name="haystack"/> holds every word of <paramref name="query"/>; a blank query leaves everything.</summary>
    public static bool Matches(string haystack, string query) =>
        PaletteMatcher.Terms(WithoutMarks(query)).All(term => haystack.Contains(term, StringComparison.Ordinal));

    /// <summary>A file may write "ó" as "o" and an accent after it, which the palette's folding leaves in.</summary>
    private static string WithoutMarks(string text) =>
        string.Concat(text.Where(c => char.GetUnicodeCategory(c) != UnicodeCategory.NonSpacingMark));
}
