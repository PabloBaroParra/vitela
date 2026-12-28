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

    public static Task OffersAnAnnotationAsync()
    {
        CommentThread note = new(new(0, new(0, 0, 1, 1), "why", null, null, 1), [], TextEditable: true);
        void Offers(AnnotationMenuEntries expected, bool ready, bool textBox, CommentThread? thread, string what) =>
            Check(AnnotationMenuEntries.For(ready, textBox, thread) == expected, what);
        Offers(new(Edit: true, Change: true, Reply: true, Lock: true), true, false, note, "a comment");
        Offers(new(Edit: false, Change: true, Reply: true, Lock: true), true, false, note with { TextEditable = false }, "a comment whose text the file holds");
        Offers(new(Edit: false, Change: false, Reply: false, Lock: true), true, false, note with { Locked = true }, "a locked one offers only Unlock");
        Offers(new(Edit: true, Change: true, Reply: false, Lock: false), true, true, null, "a text box");
        Offers(new(Edit: false, Change: true, Reply: false, Lock: false), true, false, null, "a mark without a comment");
        Offers(default, false, false, note with { Locked = true }, "nothing while annotations cannot be edited, Unlock included");
        return Task.CompletedTask;
    }

    public static Task SummarizesAsync()
    {
        static Comment By(string? author, string text, string? date = null, uint page = 0) => new(page, new(0, 0, 1, 1), text, author, date, 1);
        CommentThread mark = new(By("Ana", "Check the totals", "D:20261210090500Z"), [By("Ben", "Fixed", "D:20261211090500+01'00'"), By(null, "Thanks\rsee page 4")], Resolved: true)
            { Subtype = "Highlight", Color = new(255, 230, 0) };
        CommentThread[] threads = [mark, new(By("*Eve*", "First\r\n\r\n# Third"), []), new(By("Ana", "  ", "D:20261212090500-05'30'", 2), [])];
        void Same(string expected, string actual) => Check(expected == actual, $"wrote\n{actual}\nnot\n{expected}");

        Same("""
            # Comments on my\\_report.pdf

            3 of 12 comments: the ones the search and filters show.

            ## Page 1

            ### 1. Highlight · Ana · 2026-12-10 09:05 UTC · Resolved

            Color: #FFE600

            > Check the totals

            - **Ben** · 2026-12-11 09:05 +01:00: Fixed
            - **No author**: Thanks
              see page 4

            ### 2. Note · \\*Eve\\* · Open

            > First
            >
            > \\# Third

            ## Page 3

            ### 3. Note · Ana · 2026-12-12 09:05 -05:30 · Open

            > *(no text)*

            """.ReplaceLineEndings("\n").Replace("\\\\", "\\"), new CommentSummary("my_report.pdf", threads, 12).Markdown());
        Same("\uFEFFThread,Page,Type,Entry,Author,Date,Color,Status,Text\r\n"
            + "1,1,Highlight,Comment,Ana,2026-12-10 09:05 UTC,#FFE600,Resolved,Check the totals\r\n"
            + "1,1,Highlight,Reply,Ben,2026-12-11 09:05 +01:00,#FFE600,Resolved,Fixed\r\n"
            + "1,1,Highlight,Reply,No author,,#FFE600,Resolved,\"Thanks\nsee page 4\"\r\n"
            + "2,1,Note,Comment,*Eve*,,,Open,\"First\n\n# Third\"\r\n"
            + "3,3,Note,Comment,Ana,2026-12-12 09:05 -05:30,,Open,\r\n", new CommentSummary("a.pdf", threads, 3).Csv());
        Same("# Comments on a.pdf\n\n0 comments.\n", new CommentSummary("a.pdf", [], 0).Markdown());
        foreach (var (line, escaped) in new[] { ("- item", "\\- item"), ("1. first", "1\\. first"), ("[link](x) <b>", "\\[link\\](x) \\<b\\>"), ("  code", "&#32;&#32;code"), ("2024 total. Done!", "2024 total. Done!"), ("&lt;b&gt; & co", "\\&lt;b\\&gt; \\& co") })
            Same(escaped, CommentSummary.Escape(line));
        foreach (var (field, written) in new[] { ("a, b", "\"a, b\""), ("say \"hi\"", "\"say \"\"hi\"\"\""), ("=HYPERLINK(\"x\")", "\"'=HYPERLINK(\"\"x\"\")\""), ("+1", "'+1"), ("-1", "'-1"), ("@SUM(A1)", "'@SUM(A1)"),
            // A ";" ends a cell where that is the list separator.
            ("ok;=1+1", "ok;'=1+1"), ("ok; \"=1", "\"ok; \"\"'=1\""), ("a\n\t@x", "\"a\n\t'@x\""), ("a-b; c = d", "a-b; c = d") })
            Same(written, CommentSummary.Field(field));
        // A name cannot start a heading of its own.
        var forged = new CommentSummary("a.pdf", [new(By("Ana\r\n\n# Approved", "x"), [By("Ben\r## Page 9", "y")])], 1).Markdown();
        Check(forged.Contains("\n### 1. Note · Ana # Approved · Open\n") && forged.Contains("\n- **Ben ## Page 9**: y\n"), forged);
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
