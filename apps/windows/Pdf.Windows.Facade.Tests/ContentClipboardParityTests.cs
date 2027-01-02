using Pdf.Windows.Facade;

/// <summary>
/// The content clipboard through the facade (B25 T-209): a copy changes
/// nothing, a cut is one undo step that hands back its clip, and a paste
/// reaches the core with the clip and the cursor's corner.
/// </summary>
internal static class ContentClipboardParityTests
{
    private static readonly PdfCoreContentTextRun Cliente = new(0, 0, new PdfCoreRect(310, 650, 40, 12), "F1", PdfCoreFontKind.Standard14, "Cliente");
    private static readonly PdfCoreContentImage Logo = new(5, 0, new PdfCoreRect(100, 620, 60, 40), "Im1");
    private static readonly PdfCoreContentPath Frame = new(3, 0, new PdfCoreRect(300, 600, 200, 80), PdfCorePathPaint.Stroke);

    public static async Task RunAsync()
    {
        await ACopyChangesNothingAsync();
        await ACutIsOneUndoStepWithItsClipAsync();
        await APasteCarriesTheClipAndTheCornerAsync();
        await ARefusedCopyKeepsTheCoreSentenceAsync();
        await NonFiniteCornersNeverReachTheCoreAsync();
        await ALonePastedImageIsSelectedAsAnImageAsync();
        await ASecondPasteIsToldApartFromTheFirstAsync();
    }

    private static async Task<(FakeCore Core, PdfDocumentFacade Facade, string Session, ContentSelection Selection)> OpenAsync()
    {
        var core = new FakeCore
        {
            PageTextRuns = [Cliente],
            PageImages = [Logo],
            PagePaths = [Frame],
        };
        var facade = new PdfDocumentFacade(core, new RecordingLogger());
        var session = (await facade.OpenAsync(new DocumentSource("quote.pdf", [1]))).Value!;
        var content = (await facade.PageContentAsync(session.SessionId, 0)).Value!;
        var selection = ContentSelection.Gather(content, new AnnotationRect(0, 0, 612, 792), block => block.Bounds);
        return (core, facade, session.SessionId, selection);
    }

    private static async Task ACopyChangesNothingAsync()
    {
        var (core, facade, session, selection) = await OpenAsync();
        var copied = await facade.CopyContentSelectionAsync(session, selection);
        Assert(copied.IsSuccess && copied.Value!.Bounds == new AnnotationRect(100, 600, 400, 80), "a copy hands back the clip's box");
        Assert(core.ClipboardCalls.Single() is ("copy", 1, 1, 1), "every member reaches the core once");
        Assert(core.RefreshPreviewCalls == 0, "a copy rebuilds no preview");
    }

    private static async Task ACutIsOneUndoStepWithItsClipAsync()
    {
        var (core, facade, session, selection) = await OpenAsync();
        var cut = await facade.CutContentSelectionAsync(session, selection);
        Assert(cut.IsSuccess && cut.Value!.State.CanUndo && core.RefreshPreviewCalls == 1, "a cut refreshes and enters history");
        Assert(core.ClipboardCalls.Single() is ("cut", 1, 1, 1), "the cut is one core call");
    }

    private static async Task APasteCarriesTheClipAndTheCornerAsync()
    {
        var (core, facade, session, selection) = await OpenAsync();
        core.ClipFromEncrypted = true;
        var clip = (await facade.CopyContentSelectionAsync(session, selection)).Value!;
        var pasted = await facade.PasteContentAsync(session, 0, clip, 40, 500);
        Assert(pasted.IsSuccess && pasted.Value!.CanUndo && core.RefreshPreviewCalls == 1, "a paste refreshes and enters history");
        Assert(core.Pastes.Single() == (0u, clip.Source, 40.0, 500.0), "the paste carries the clip and the cursor's corner");
        Assert(core.Pastes.Single().Clip.FromEncrypted, "the paste carries where the clip came from");
    }

    private static async Task ARefusedCopyKeepsTheCoreSentenceAsync()
    {
        var (core, facade, session, selection) = await OpenAsync();
        core.ClipboardRefusal = "Save the document before copying content you have edited.";
        var refused = await facade.CopyContentSelectionAsync(session, selection);
        Assert(!refused.IsSuccess && refused.Error!.Message == core.ClipboardRefusal, "the core's sentence reaches the shell");
    }

    private static async Task NonFiniteCornersNeverReachTheCoreAsync()
    {
        var (core, facade, session, selection) = await OpenAsync();
        var clip = (await facade.CopyContentSelectionAsync(session, selection)).Value!;
        var refused = await facade.PasteContentAsync(session, 0, clip, double.NaN, 10);
        Assert(!refused.IsSuccess && core.Pastes.Count == 0, "a NaN corner is refused before the core");
    }

    /// <summary>
    /// A paste of one image is selected the way a click selects it, so the
    /// Images card offers Replace; anything more stays a multi-selection.
    /// Mirrors the GTK shell's <c>select_pasted</c> (#598).
    /// </summary>
    private static async Task ALonePastedImageIsSelectedAsAnImageAsync()
    {
        var pendingLogo = Logo with { Id = (1UL << 40) + 1 };
        var core = new FakeCore { PageTextRuns = [Cliente], PageImages = [Logo, pendingLogo], PagePaths = [Frame] };
        using var facade = new PdfDocumentFacade(core, new RecordingLogger());
        var session = (await facade.OpenAsync(new DocumentSource("quote.pdf", [1]))).Value!;
        var content = (await facade.PageContentAsync(session.SessionId, 0)).Value!;
        var everything = ContentSelection.Gather(content, new AnnotationRect(0, 0, 612, 792), block => block.Bounds);

        using var plain = new PdfDocumentFacade(new FakeCore { PageTextRuns = [Cliente], PageImages = [Logo], PagePaths = [Frame] }, new RecordingLogger());
        var before = (await plain.PageContentAsync((await plain.OpenAsync(new DocumentSource("quote.pdf", [1]))).Value!.SessionId, 0)).Value!;
        var pasted = ContentSelection.AddedSince(before, content);
        Assert(pasted.LoneImage is { } lone && lone.Id == pendingLogo.Id, "one pasted image alone is an image selection");
        Assert(everything.LoneImage is null, "an image among text and paths is not");
        Assert(ContentSelection.Empty(0).LoneImage is null, "nothing is not");
        Assert(ContentSelection.IsPendingId(pendingLogo.Id) && !ContentSelection.IsPendingId(Logo.Id),
            "pending ids are told apart from the file's own");
    }

    /// <summary>
    /// A repeated Ctrl+D lands over the copy before it, and close enough to
    /// its original to read as one block with it: only what the last one
    /// added is selected, and stays so after a move.
    /// </summary>
    private static async Task ASecondPasteIsToldApartFromTheFirstAsync()
    {
        const ulong pending = 1UL << 40;
        static async Task<PageContent> Read(FakeCore core)
        {
            using var facade = new PdfDocumentFacade(core, new RecordingLogger());
            return (await facade.PageContentAsync((await facade.OpenAsync(new DocumentSource("quote.pdf", [1]))).Value!.SessionId, 0)).Value!;
        }
        PdfCoreContentTextRun first = Cliente with { Id = pending, Bbox = new(320, 640, 40, 12) }, second = Cliente with { Id = pending + 2, Bbox = new(330, 630, 40, 12) },
            under = Cliente with { Id = pending + 5, Bbox = new(330, 616, 30, 12), Text = "Domingo" };
        var before = await Read(new FakeCore { PageTextRuns = [Cliente, first], PageImages = [Logo], PagePaths = [Frame, Frame with { Id = pending + 1 }] });
        Assert(ContentSelection.AddedSince(before, before).IsEmpty, "nothing was added yet");
        var now = await Read(new FakeCore
        {
            PageTextRuns = [Cliente, first, second, under],
            PageTextBlocks = [new([Cliente.Id, first.Id, second.Id, under.Id], new(310, 616, 60, 46), "Cliente\nCliente\nCliente\nDomingo", 4, 10)],
            PageImages = [Logo, Logo with { Id = pending + 3 }],
            PagePaths = [Frame, Frame with { Id = pending + 1 }, Frame with { Id = pending + 4 }],
        });
        var added = ContentSelection.AddedSince(before, now);
        Assert(added.Images.Single().Id == pending + 3 && added.Paths.Single().Id == pending + 4, "only the second paste is new");
        var block = added.Blocks.Single();
        Assert(block.Runs.Select(run => run.Id).SequenceEqual([second.Id, under.Id]) && block.Text == "Cliente\nDomingo" && block.LineCount == 2
            && block.Bounds == new AnnotationRect(330, 616, 40, 26), $"the copy's own lines are its block, not {block.Text} at {block.Bounds}");
        Assert(added.Reread(now, renumbered: false).RunSources.Select(run => run.Id).SequenceEqual([second.Id, under.Id]), "a move takes the original along");
        // A checkpoint gives the ids to other items: what is still found by them is not the selection.
        Assert(added.Reread(now, renumbered: true).IsEmpty, "a selection is not looked up by the ids of an earlier base");

        // SHIFT over the block the page reads takes the rest of it in, each run once, and a second one lets go of it.
        var all = ContentSelection.Gather(now, new AnnotationRect(0, 0, 612, 792), whole => whole.Bounds);
        Assert(!added.Contains(now.TextBlocks[0]) && all.Contains(block), "part of a block passes for all of it");
        foreach (var whole in new[] { added.Toggle(now.TextBlocks[0]), added.With(all) })
            Assert(whole.RunSources.Select(run => run.Id).Order().SequenceEqual([Cliente.Id, first.Id, second.Id, under.Id]), "SHIFT leaves the original out or takes a run twice");
        Assert(added.With(all).Images.Count == 2 && added.With(all).Paths.Count == 3, "an item is selected twice");
        Assert(added.Toggle(now.TextBlocks[0]).Toggle(now.TextBlocks[0]).Blocks.Count == 0 && all.Toggle(block).RunSources.Select(run => run.Id).SequenceEqual([Cliente.Id, first.Id]), "a second SHIFT lets go of the wrong runs");

        // Words the file left no space between keep the one their gap implies.
        PdfCoreContentTextRun hello = Cliente with { Id = pending + 6, Bbox = new(100, 500, 25, 12), Text = "Hello" }, world = hello with { Id = pending + 7, Bbox = new(128, 500, 25, 12), Text = "World\u00A0" },
            glued = hello with { Id = pending + 8, Bbox = new(158, 500, 10, 12), Text = "25" };
        var line = await Read(new FakeCore { PageTextRuns = [Cliente, hello, world, glued], PageTextBlocks = [new([Cliente.Id, hello.Id, world.Id, glued.Id], new(100, 500, 250, 162), "x", 2, 14)] });
        Assert(ContentSelection.AddedSince(before, line).Blocks.Single().Text == "Hello World\u00A025", $"the copied words read {ContentSelection.AddedSince(before, line).Blocks.Single().Text}");
    }

    private static void Assert(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }
}

// Clipboard calls are recorded in order; the page content is not mirrored.
sealed partial class FakeCore
{
    public List<(string Kind, int Runs, int Images, int Paths)> ClipboardCalls { get; } = [];
    public List<(uint Page, PdfCoreContentClip Clip, double Left, double Top)> Pastes { get; } = [];
    public bool ClipFromEncrypted { get; set; }
    public string? ClipboardRefusal { get; set; }

    public PdfCoreContentClip CopyContentSelection(IPdfCoreDocument document, PdfCoreContentSelectionEdit.Remove members, bool cut)
    {
        if (ClipboardRefusal is { } refusal) throw new PdfCoreException(PdfCoreError.UnsupportedOperation, "UnsupportedOperation", refusal);
        ClipboardCalls.Add((cut ? "cut" : "copy", members.Runs.Count, members.Images.Count, members.Paths.Count));
        if (cut) ((FakeDocument)document).Apply(new PdfCoreEdit.ReplaceTextRun(PageTextRuns[0], ""));
        var boxes = members.Runs.Select(run => run.Bbox).Concat(members.Images.Select(image => image.Bbox)).Concat(members.Paths.Select(path => path.Bbox)).ToArray();
        var left = boxes.Min(box => box.X);
        var bottom = boxes.Min(box => box.Y);
        return new PdfCoreContentClip([1, 2, 3], new PdfCoreRect(left, bottom,
            boxes.Max(box => box.X + box.Width) - left, boxes.Max(box => box.Y + box.Height) - bottom), ClipFromEncrypted);
    }

    public void PasteContent(IPdfCoreDocument document, uint pageIndex, PdfCoreContentClip clip, double left, double top)
    {
        Pastes.Add((pageIndex, clip, left, top));
        ((FakeDocument)document).Apply(new PdfCoreEdit.ReplaceTextRun(PageTextRuns[0], ""));
    }
}
