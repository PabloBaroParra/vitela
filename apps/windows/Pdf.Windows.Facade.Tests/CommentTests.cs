using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>What a comment's card says and does (GTK #877 to #883).</summary>
internal static class CommentTests
{
    public static Task WordsDatesAsync()
    {
        var zone = TimeZoneInfo.CreateCustomTimeZone("test", TimeSpan.FromHours(2), "test", "test");
        var now = new DateTimeOffset(2026, 3, 1, 0, 30, 0, TimeSpan.FromHours(2));
        foreach (var (date, words) in new (string?, string?)[]
        {
            // 22:07 in London is already the next day here.
            ("D:20260228220700Z", "Today, 00:07"),
            ("D:20260301000700+02'00'", "Today, 00:07"),
            ("D:20260228235900+02'00'", "Yesterday"),
            ("D:20260227120000-05'30'", "27 Feb"),
            ("D:20260305120000Z", "5 Mar"),
            ("D:20251212120000Z", "12 Dec 2025"),
            // The ends of the calendar, which a file may well name.
            ("D:99991231235959Z", "31 Dec 9999"), ("D:00010101000000+02'00'", null), ("D:00010102000000Z", "2 Jan 1"),
            ("D:20261399000000Z", null), ("yesterday", null), ("", null), (null, null),
        })
            Check(CommentDate.Words(date, now, zone) == words, $"{date} reads {CommentDate.Words(date, now, zone)}, not {words}");
        return Task.CompletedTask;
    }

    public static async Task RemovesFileCommentAsync()
    {
        var core = new FakeCore();
        using var facade = new PdfDocumentFacade(core, new RecordingLogger());
        var session = (await facade.OpenAsync(new DocumentSource("comments.pdf", [1]))).Value!.SessionId;
        core.LastDocument!.Comments.Add(new(new Comment(0, new(1, 2, 3, 4), "from the file", null, null, 9), []));
        var before = core.RefreshPreviewCalls;
        var removed = await facade.RemoveFileCommentAsync(session, 9, 0);
        Check(removed.IsSuccess && removed.Value!.Comments.Count == 0 && removed.Value.CanUndo, "the comment was not removed as an edit");
        Check(core.RefreshPreviewCalls == before + 1, "the page still shows the comment");
        await facade.UndoAsync(session);
        Check(core.RefreshPreviewCalls == before + 2, "undoing left the page without the comment");
        Check(!(await facade.RemoveFileCommentAsync("gone", 9, 0)).IsSuccess, "a closed document cannot change");
    }

    public static Task SearchesAsync()
    {
        static Comment Said(string? author, string text) => new(0, new(0, 0, 1, 1), text, author, null, 1);
        var haystack = CommentSearch.Haystack(new(Said("Zoë", "Revisión del\rcontrato"), [Said(null, "Firmado YA"), Said("Ana", "ok")]));
        foreach (var (query, found) in new[]
        {
            ("", true), ("   ", true), ("revision", true), ("CONTRATO revisión", true), ("zoe firmado", true), ("ana", true),
            ("contrato perdido", false),
            // The end of one field and the start of the next are not a word.
            ("zoerevision", false), ("yaana", false),
        })
            Check(CommentSearch.Matches(haystack, query) == found, $"\"{query}\" should {(found ? "" : "not ")}find the thread");
        // An accent written apart from its letter.
        Check(CommentSearch.Matches(haystack, "revisio\u0301n") && CommentSearch.Matches(CommentSearch.Haystack(new(Said(null, "Revisio\u0301n"), [])), "revisión"), "a separate accent hides the word");
        return Task.CompletedTask;
    }

    private static void Check(bool value, string message)
    {
        if (!value) throw new InvalidOperationException(message);
    }
}
