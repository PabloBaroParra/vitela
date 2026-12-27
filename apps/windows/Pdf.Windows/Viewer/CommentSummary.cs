using System.Text;
using System.Text.RegularExpressions;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;

namespace Pdf.Windows.Viewer;

/// <summary>
/// A review summary of comment threads as a plain file (GTK #913): Markdown to
/// read, CSV for a spreadsheet, in the reader's language.
/// </summary>
/// <param name="Document">The document's file name.</param>
/// <param name="Threads">The threads listed, in the cards' order.</param>
/// <param name="Total">How many the document holds: more when only the shown ones are listed.</param>
internal sealed partial record CommentSummary(string Document, IReadOnlyList<CommentThread> Threads, int Total)
{
    /// <summary>
    /// One section per page and one heading per thread, its text quoted and
    /// its replies as a list. What the file carried is escaped, so a comment
    /// reading "# Done" shows those characters instead of becoming a heading.
    /// </summary>
    public string Markdown()
    {
        var text = new StringBuilder();
        void Line(string line = "") => text.Append(line).Append('\n');
        Line("# " + Escape(I18n.T("comments-export-heading", ("document", Document))));
        Line();
        Line(Escape(Threads.Count < Total
            ? I18n.T("comments-export-count-shown", ("shown", Threads.Count), ("count", Total))
            : I18n.T("comments-export-count-all", ("count", Total))));
        uint? page = null;
        foreach (var (index, thread) in Threads.Index())
        {
            if (page != thread.Root.PageIndex)
            {
                page = thread.Root.PageIndex;
                Line();
                Line("## " + Escape(I18n.T("comments-filter-page-number", ("page", page.Value + 1))));
            }
            string?[] facts = [Kind(thread), Author(thread.Root), CommentDate.Stamp(thread.Root.Date), Status(thread)];
            Line();
            Line($"### {index + 1}. {string.Join(" · ", facts.OfType<string>().Select(Escape))}");
            Line();
            if (thread.Color is { } color)
            {
                Line(Escape(I18n.T("comments-export-color", ("color", MarkupColors.Hex(color)))));
                Line();
            }
            foreach (var line in Body(thread.Root)) Line(line.Length == 0 ? ">" : "> " + line);
            if (thread.Replies.Count > 0) Line();
            foreach (var reply in thread.Replies)
            {
                var when = CommentDate.Stamp(reply.Date) is { } stamp ? " · " + stamp : "";
                Line($"- **{Escape(Author(reply))}**{when}: {string.Join("\n  ", Body(reply))}");
            }
        }
        return text.ToString();
    }

    /// <summary>
    /// One row per comment, replies included, each with its thread's number,
    /// page, type, colour and status, so sorting never loses which it belongs
    /// to. RFC 4180, with the byte order mark spreadsheets need for accents.
    /// </summary>
    public string Csv()
    {
        var text = new StringBuilder("\uFEFF");
        void Row(params IEnumerable<string?> fields) => text.AppendJoin(',', fields.Select(field => Field(field ?? ""))).Append("\r\n");
        Row(I18n.T("comments-export-thread"), I18n.T("comments-export-page"), I18n.T("comments-export-type"),
            I18n.T("comments-export-entry"), I18n.T("comments-export-author"), I18n.T("comments-export-date"),
            I18n.T("comments-export-color-column"), I18n.T("comments-export-status"), I18n.T("comments-export-text"));
        foreach (var (index, thread) in Threads.Index())
            foreach (var comment in thread.Replies.Prepend(thread.Root))
                Row($"{index + 1}", $"{thread.Root.PageIndex + 1}", Kind(thread),
                    I18n.T(ReferenceEquals(comment, thread.Root) ? "comments-export-entry-comment" : "comments-export-entry-reply"),
                    Author(comment), CommentDate.Stamp(comment.Date), thread.Color is { } color ? MarkupColors.Hex(color) : null, Status(thread), Text(comment));
        return text.ToString();
    }

    private static string Kind(CommentThread thread) => I18n.T(CommentFilter.LabelKey(CommentFilter.KindOf(thread.Subtype)));

    /// <summary>On one line: a name with a line break would start a heading of its own.</summary>
    private static string Author(Comment comment) => string.IsNullOrWhiteSpace(comment.Author)
        ? I18n.T("comments-filter-no-author")
        : string.Join(' ', comment.Author.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries));

    private static string Status(CommentThread thread) => I18n.T(thread.Resolved ? "comments-resolved" : "comments-export-open");

    /// <summary>A PDF may end a comment's lines with a lone carriage return.</summary>
    private static string Text(Comment comment) => comment.Contents.ReplaceLineEndings("\n").Trim();

    private static IEnumerable<string> Body(Comment comment) => Text(comment) is { Length: > 0 } text
        ? text.Split('\n').Select(line => Escape(line.TrimEnd()))
        : [$"*{Escape(I18n.T("comments-export-no-text"))}*"];

    /// <summary>Escapes what Markdown reads as markup: inline marks anywhere, block marks at the start.</summary>
    internal static string Escape(string line)
    {
        var rest = line.TrimStart();
        // Leading spaces would make an indented code block.
        var text = new StringBuilder(line[..^rest.Length].Replace(" ", "&#32;").Replace("\t", "&#9;"));
        var digits = rest.TakeWhile(char.IsAsciiDigit).Count();
        for (var at = 0; at < rest.Length; at++)
        {
            if ((at == 0 && "#-+=".Contains(rest[at])) || (digits > 0 && at == digits && ".)".Contains(rest[at])) || "\\`*_[]<>|~&".Contains(rest[at])) text.Append('\\');
            text.Append(rest[at]);
        }
        return text.ToString();
    }

    /// <summary>
    /// One CSV field. Whoever wrote the PDF wrote the comment, and opening its
    /// summary must never run a formula: what starts like one gets a "'". Not only
    /// at the field's start: where the list separator is ";", as in Spanish,
    /// a spreadsheet starts a cell after each ";", tab or line break inside it.
    /// </summary>
    internal static string Field(string field)
    {
        field = FormulaStart().Replace(field, "'$0");
        return field.AsSpan().IndexOfAny(",\"\n\r") < 0 ? field : $"\"{field.Replace("\"", "\"\"")}\"";
    }

    [GeneratedRegex("""(?<=(?:^|[;\t\r\n])[ "]*)[=+\-@]""")]
    private static partial Regex FormulaStart();
}
