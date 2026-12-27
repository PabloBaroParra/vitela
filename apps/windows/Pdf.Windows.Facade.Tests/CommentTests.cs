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
        var removed = await facade.RemoveFileCommentsAsync(session, new PdfCoreEdit.Remove(9));
        Check(removed.IsSuccess && removed.Value!.Comments.Count == 0 && removed.Value.CanUndo, "the comment was not removed as an edit");
        Check(core.RefreshPreviewCalls == before + 1, "the page still shows the comment");
        await facade.UndoAsync(session);
        Check(core.RefreshPreviewCalls == before + 2, "undoing left the page without the comment");
        Check(!(await facade.RemoveFileCommentsAsync("gone", new PdfCoreEdit.Remove(9))).IsSuccess, "a closed document cannot change");
    }

    public static Task PlansRemovalAsync()
    {
        static CommentThread With(ulong? id, bool locked = false, bool certified = false) =>
            new(new(0, new(0, 0, 1, 1), "text", null, null, id), [], Locked: locked) { Certified = certified };
        var plan = CommentRemoval.Of([With(1), With(2, locked: true), With(null), With(3, certified: true), With(4), With(5, locked: true, certified: true)]);
        Check(plan.Goes.Select(thread => thread.Root.AnnotationId).SequenceEqual([1ul, 4ul]), "the wrong threads go");
        Check((plan.Locked, plan.Certified, plan.ReadOnly, plan.Kept) == (2, 1, 1, 4), $"kept {plan}");
        return Task.CompletedTask;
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

    public static Task FiltersAsync()
    {
        AnnotationColor red = new(255, 0, 0), blue = new(0, 0, 255), grey = new(9, 9, 9);
        static Comment By(string? author, uint page = 0) => new(page, new(0, 0, 1, 1), "text", author, null, 1);
        CommentThread note = new(By("Zoë"), [By("ana")]), mark = new(By(null, 1), []) { Subtype = "Highlight", Color = blue },
            wave = new(By("Eva", 1), []) { Subtype = "Squiggly", Color = red }, box = new(By("Eva", 10), []) { Subtype = "Polygon", Color = grey };
        CommentThread[] all = [note, mark, wave, box];
        static CommentFacet F(CommentFacetGroup group, object? value) => new(group, value);
        const CommentFacetGroup author = CommentFacetGroup.Author, page = CommentFacetGroup.Page, color = CommentFacetGroup.Color, kind = CommentFacetGroup.Kind;

        CommentFacet[] offered = [F(author, "ana"), F(author, "Eva"), F(author, "Zoë"), F(author, null), F(page, 0u), F(page, 1u), F(page, 10u),
            F(color, grey), F(color, red), F(color, blue), F(kind, CommentKind.Note), F(kind, CommentKind.Highlight), F(kind, CommentKind.Underline), F(kind, CommentKind.Shape)];
        Check(CommentFilter.Offered(all).SequenceEqual(offered), "offers " + string.Join(", ", CommentFilter.Offered(all)));

        // The reds sit on both sides of the hue circle's seam.
        AnnotationColor almostRed = new(255, 0, 1);
        Check(CommentFilter.Offered([mark, mark with { Color = almostRed }, wave]).Where(facet => facet.Group == color).Select(facet => facet.Value).SequenceEqual([red, almostRed, blue]), "the reds are apart");

        void Keeps(CommentThread[] kept, params CommentFacet[] picked) =>
            Check(all.Where(thread => CommentFilter.Keeps(picked.ToHashSet(), thread)).SequenceEqual(kept), string.Join(", ", picked.AsEnumerable()) + " keeps the wrong threads");
        Keeps(all);
        Keeps([note], F(author, "ana"));
        Keeps([mark], F(author, null));
        Keeps([mark, wave, box], F(author, null), F(author, "Eva"));
        Keeps([wave], F(author, "Eva"), F(page, 1u));
        Keeps([wave, box], F(color, red), F(color, grey));
        Keeps([], F(color, red), F(kind, CommentKind.Shape));
        return Task.CompletedTask;
    }

    private static void Check(bool value, string message)
    {
        if (!value) throw new InvalidOperationException(message);
    }
}
