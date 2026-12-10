using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>
/// The page rail's thumbnails (GTK #736 <c>thumbnails.rs</c>,
/// <c>document/rail/window.rs</c>, <c>rail/row.rs</c>): one cache shared with
/// Organize, keyed by page identity rather than position and emptied at the
/// moments a picture goes stale; the rows near the viewport, nearest first;
/// a page-shaped box; and a render lane of its own in the facade, so a
/// thumbnail never takes a page render's place.
/// </summary>
internal static class PageThumbnailsTests
{
    public static async Task RunAsync()
    {
        TheSamePageAtTwoResolutionsIsTwoEntries();
        InvalidatingEmptiesTheCacheAndRetiresRendersInFlight();
        ARenderThatStartedBeforeAnInvalidationIsNotCached();
        ForgettingOnePageDropsItsEverySizeAndKeepsTheOthers();
        ForgettingAPageDoesNotLeakItsBytes();
        GoingOverBudgetEvictsTheLeastRecentlyUsedPage();
        ReplacingAKeyDoesNotLeakItsOldBytes();
        RetiringKeepsThePicturesButDropsRendersInFlight();
        ResetMintsKeysNoEarlierDocumentUsed();
        AMovedPageKeepsItsKey();
        InsertedAndRemovedPagesShiftTheRest();
        MirroringAPageCardEditKeepsIdentityAndNamesTheTurnedPage();
        MirroringABlockEditUsesTheSnapshotItWasResolvedAgainst();
        MirroringTheCanvasAndWholeDocumentEdits();
        AnEditTheKeysCannotFollowAsksForAReset();
        ALongRailRendersOnlyTheVisibleRowsAndASmallMargin();
        TheMarginStopsAtTheEndsOfTheRail();
        BeforeALayoutTheTopRowsAreRendered();
        ARangeFromALongerRailIsCutDown();
        TheKeptRowsReachFurtherThanTheRenderedOnes();
        AThumbnailHasItsPagesProportions();
        AnExtremeOrEmptyPageStillGetsAUsableRow();
        APageIsRenderedAsWideAsItsBox();
        await AThumbnailNeverCancelsThePageRenderAsync();
        await ThumbnailsOfOnePageDoNotSupersedeEachOtherAsync();
        await AThumbnailForAReplacedSessionIsDiscardedAsync();
        await AThumbnailPastTheLastPageFailsAsync();
    }

    private static void Equal<T>(T expected, T actual, string message)
    {
        if (!EqualityComparer<T>.Default.Equals(expected, actual))
            throw new InvalidOperationException($"{message}: expected {expected}, got {actual}");
    }

    private static void Sequence<T>(IEnumerable<T> expected, IEnumerable<T> actual, string message)
    {
        if (!expected.SequenceEqual(actual))
            throw new InvalidOperationException($"{message}: expected [{string.Join(", ", expected)}], got [{string.Join(", ", actual)}]");
    }

    private static void True(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }

    private sealed class Picture;

    private static ThumbnailKey Key(ulong page, uint dpi = 20) => new(page, dpi);

    private static void TheSamePageAtTwoResolutionsIsTwoEntries()
    {
        var cache = new ThumbnailCache<Picture>();
        cache.Insert(Key(1, 20), new Picture(), 16, cache.Generation);
        cache.Insert(Key(1, 40), new Picture(), 16, cache.Generation);
        Equal(2, cache.Count, "the rail's and Organize's sizes of one page");
        True(cache.TryGet(Key(1, 20), out _) && cache.TryGet(Key(1, 40), out _), "both sizes are served");
    }

    private static void InvalidatingEmptiesTheCacheAndRetiresRendersInFlight()
    {
        var cache = new ThumbnailCache<Picture>();
        var inFlight = cache.Generation;
        cache.Insert(Key(1), new Picture(), 16, inFlight);
        cache.Invalidate();
        Equal(0, cache.Count, "an invalidated cache holds nothing");
        Equal(0L, cache.Bytes, "nor counts any bytes");
        True(!cache.IsCurrent(inFlight), "a render started before the invalidation is stale");
        True(cache.IsCurrent(cache.Generation), "a render started now is current");
    }

    private static void ARenderThatStartedBeforeAnInvalidationIsNotCached()
    {
        var cache = new ThumbnailCache<Picture>();
        var inFlight = cache.Generation;
        cache.Invalidate();
        True(!cache.Insert(Key(1), new Picture(), 16, inFlight), "a stale render is refused");
        Equal(0, cache.Count, "and leaves the cache empty");
    }

    private static void ForgettingOnePageDropsItsEverySizeAndKeepsTheOthers()
    {
        var cache = new ThumbnailCache<Picture>();
        var inFlight = cache.Generation;
        cache.Insert(Key(1, 20), new Picture(), 16, inFlight);
        cache.Insert(Key(1, 40), new Picture(), 16, inFlight);
        cache.Insert(Key(2, 20), new Picture(), 16, inFlight);
        cache.ForgetPage(1);
        True(!cache.TryGet(Key(1, 20), out _) && !cache.TryGet(Key(1, 40), out _), "both sizes of the turned page go");
        True(cache.TryGet(Key(2, 20), out _), "the page beside it did not turn");
        // No reopen swaps a pdfium handle here: a render already out for the
        // turned page would land the old angle under its key.
        True(!cache.IsCurrent(inFlight), "renders out before the turn are retired");
    }

    private static void ForgettingAPageDoesNotLeakItsBytes()
    {
        var cache = new ThumbnailCache<Picture>(budgetBytes: 100);
        cache.Insert(Key(1), new Picture(), 80, cache.Generation);
        cache.ForgetPage(1);
        cache.Insert(Key(2), new Picture(), 80, cache.Generation);
        True(cache.TryGet(Key(2), out _), "a forgotten page's bytes no longer count");
        Equal(80L, cache.Bytes, "the running total");
    }

    private static void GoingOverBudgetEvictsTheLeastRecentlyUsedPage()
    {
        var cache = new ThumbnailCache<Picture>(budgetBytes: 100);
        cache.Insert(Key(1), new Picture(), 50, cache.Generation);
        cache.Insert(Key(2), new Picture(), 50, cache.Generation);
        True(cache.TryGet(Key(1), out _), "touching page 1 makes page 2 the oldest");
        cache.Insert(Key(3), new Picture(), 50, cache.Generation);
        True(!cache.TryGet(Key(2), out _), "the oldest goes first");
        True(cache.TryGet(Key(1), out _) && cache.TryGet(Key(3), out _), "the recent ones stay");
    }

    private static void ReplacingAKeyDoesNotLeakItsOldBytes()
    {
        var cache = new ThumbnailCache<Picture>(budgetBytes: 100);
        for (var i = 0; i < 4; i++) cache.Insert(Key(1), new Picture(), 80, cache.Generation);
        Equal(1, cache.Count, "one entry, replaced four times");
        True(cache.TryGet(Key(1), out _), "the only entry is not evicted by its own replacements");
    }

    private static void RetiringKeepsThePicturesButDropsRendersInFlight()
    {
        var cache = new ThumbnailCache<Picture>();
        var inFlight = cache.Generation;
        cache.Insert(Key(1), new Picture(), 16, inFlight);
        // A page edit is about to rebuild the preview: what is cached is
        // still the right picture of its page, a render asked of the old
        // layout may not be.
        cache.Retire();
        True(cache.TryGet(Key(1), out _), "a move does not cost a single cached picture");
        True(!cache.IsCurrent(inFlight), "a render asked before the edit is dropped");
    }

    private static void ResetMintsKeysNoEarlierDocumentUsed()
    {
        var keys = new PageKeys();
        keys.Reset(3);
        var first = keys.ToArray();
        keys.Reset(3);
        Equal(3, keys.Count, "one key per page");
        True(first.Intersect(keys.ToArray()).Count() == 0, "another document's first page is not this one's");
        Equal(3, keys.ToArray().Distinct().Count(), "every page its own key");
    }

    private static void AMovedPageKeepsItsKey()
    {
        var keys = new PageKeys();
        keys.Reset(5);
        var (a, b, c, d, e) = (keys[0], keys[1], keys[2], keys[3], keys[4]);
        keys.Move(from: 1, count: 2, to: 3);
        Sequence([a, d, e, b, c], keys.ToArray(), "a block moved to the end");
        keys.Move(from: 3, count: 1, to: 0);
        Sequence([b, a, d, e, c], keys.ToArray(), "one page moved to the front");
    }

    private static void InsertedAndRemovedPagesShiftTheRest()
    {
        var keys = new PageKeys();
        keys.Reset(3);
        var (a, b, c) = (keys[0], keys[1], keys[2]);
        keys.Insert(1, 2);
        Equal(5, keys.Count, "two pages inserted");
        True(keys[0] == a && keys[3] == b && keys[4] == c, "the pages after the insert keep their keys");
        True(new[] { a, b, c }.All(key => key != keys[1] && key != keys[2]), "inserted pages get new keys");
        keys.Remove(0, 3);
        Sequence([b, c], keys.ToArray(), "three pages removed from the front");
        Equal<ulong?>(null, keys.At(2), "no page past the end");
    }

    private static DocumentBlocksSnapshot Snapshot(params (uint Start, uint Count)[] blocks) =>
        new("session", 1, [.. blocks.Select(block => new DocumentBlock(DocumentBlockSource.Base, null, block.Start, block.Count))]);

    private static void MirroringAPageCardEditKeepsIdentityAndNamesTheTurnedPage()
    {
        var keys = new PageKeys();
        keys.Reset(4);
        var (a, b, c, d) = (keys[0], keys[1], keys[2], keys[3]);
        var snapshot = Snapshot((0, 4));

        var moved = keys.Apply(new PageEdit.OrganizePage(snapshot, 0, DocumentBlockAction.Move, 2));
        True(moved is { Turned.Count: 0 }, "a move turns nothing");
        Sequence([b, c, a, d], keys.ToArray(), "the card dragged from 1 to 3");

        var turned = keys.Apply(new PageEdit.OrganizePage(snapshot, 1, DocumentBlockAction.RotateRight));
        Sequence([c], turned!.Turned, "the turned card's page");
        Sequence([b, c, a, d], keys.ToArray(), "a turn moves nothing");

        keys.Apply(new PageEdit.OrganizePage(snapshot, 3, DocumentBlockAction.Delete));
        Sequence([b, c, a], keys.ToArray(), "the deleted card's page goes");

        keys.Apply(new PageEdit.InsertBlank(3));
        Equal(4, keys.Count, "a blank page after the last");
        Sequence([b, c, a], keys.ToArray().Take(3), "inserted at the end, nothing shifts");
    }

    private static void MirroringABlockEditUsesTheSnapshotItWasResolvedAgainst()
    {
        var keys = new PageKeys();
        keys.Reset(6);
        var all = keys.ToArray();
        var snapshot = Snapshot((0, 2), (2, 3), (5, 1));

        // The first document to the end: slot 3, after the last block.
        keys.Apply(new PageEdit.Block(snapshot, 0, DocumentBlockAction.Move, 3));
        Sequence([all[2], all[3], all[4], all[5], all[0], all[1]], keys.ToArray(), "a block moved past the others");

        keys.Reset(6);
        all = keys.ToArray();
        var turned = keys.Apply(new PageEdit.Block(snapshot, 1, DocumentBlockAction.RotateLeft));
        Sequence([all[2], all[3], all[4]], turned!.Turned, "every page of the turned document");

        keys.Apply(new PageEdit.Block(snapshot, 1, DocumentBlockAction.Delete));
        Sequence([all[0], all[1], all[5]], keys.ToArray(), "the deleted document's pages go");
    }

    private static void MirroringTheCanvasAndWholeDocumentEdits()
    {
        var keys = new PageKeys();
        keys.Reset(3);
        var all = keys.ToArray();
        Sequence([all[1]], keys.Apply(new PageEdit.Rotate(1, 90))!.Turned, "the canvas page's menu turns one page");
        Sequence(all, keys.Apply(new PageEdit.RotateAll(-90))!.Turned, "rotate all turns every page");
        keys.Apply(new PageEdit.Move(0, 2));
        Sequence([all[1], all[2], all[0]], keys.ToArray(), "a single-page move");
        keys.Apply(new PageEdit.Remove(1));
        Sequence([all[1], all[0]], keys.ToArray(), "a single-page removal");
    }

    private static void AnEditTheKeysCannotFollowAsksForAReset()
    {
        var keys = new PageKeys();
        keys.Reset(2);
        True(keys.Apply(new PageEdit.Rotate(5, 90)) is null, "a page the keys do not have");
        True(keys.Apply(new PageEdit.Block(Snapshot((0, 3)), 0, DocumentBlockAction.Delete)) is null, "a snapshot longer than the keys");
        True(keys.Apply(new PageEdit.InsertBlank(9)) is null, "an insert past the end");
        Equal(2, keys.Count, "a refused mirror changes nothing");
    }

    private static void ALongRailRendersOnlyTheVisibleRowsAndASmallMargin()
    {
        var rows = RailWindow.Wanted(1600, new PageWindow(800, 803));
        Sequence([800, 801, 802, 803], rows.Take(4), "on screen first");
        Equal(4 + 2 * RailWindow.MarginRows, rows.Count, "and a margin either side");
        True(rows.All(row => row is >= 797 and <= 806), "nothing further");
    }

    private static void TheMarginStopsAtTheEndsOfTheRail()
    {
        Sequence([0, 1, 2, 3, 4], RailWindow.Wanted(5, new PageWindow(0, 1)), "at the top");
        Sequence([2, 1, 0], RailWindow.Wanted(3, new PageWindow(2, 2)), "at the bottom");
    }

    private static void BeforeALayoutTheTopRowsAreRendered()
    {
        Sequence(Enumerable.Range(0, RailWindow.FirstRows), RailWindow.Wanted(1600, null), "a rail opens at its top");
        Sequence([0, 1], RailWindow.Wanted(2, null), "a short document");
    }

    private static void ARangeFromALongerRailIsCutDown()
    {
        Sequence([1, 0], RailWindow.Wanted(2, new PageWindow(5, 9)), "the document shrank since");
        Equal(new PageWindow(0, 1), RailWindow.Kept(2, new PageWindow(5, 9)), "kept rows too");
        Equal(0, RailWindow.Wanted(0, new PageWindow(0, 0)).Count, "no pages");
        Equal(PageWindow.Empty, RailWindow.Kept(0, null), "nothing kept without pages");
    }

    private static void TheKeptRowsReachFurtherThanTheRenderedOnes()
    {
        Equal(new PageWindow(788, 815), RailWindow.Kept(1600, new PageWindow(800, 803)), "twelve either side");
        Equal(new PageWindow(0, 15), RailWindow.Kept(1600, new PageWindow(0, 3)), "from the top");
        Equal(new PageWindow(0, RailWindow.FirstRows + RailWindow.KeptRows - 1), RailWindow.Kept(1600, null), "before a layout");
    }

    private static void AThumbnailHasItsPagesProportions()
    {
        Equal((96, 124), RailWindow.ThumbnailSize(612, 792), "letter portrait");
        Equal((96, 74), RailWindow.ThumbnailSize(792, 612), "letter landscape");
    }

    private static void AnExtremeOrEmptyPageStillGetsAUsableRow()
    {
        Equal(24, RailWindow.ThumbnailSize(1000, 10).Height, "a ribbon");
        Equal(192, RailWindow.ThumbnailSize(10, 1000).Height, "a banner");
        Equal((96, 136), RailWindow.ThumbnailSize(0, 0), "a page with no size");
    }

    private static void APageIsRenderedAsWideAsItsBox()
    {
        Equal(180u, RailWindow.ThumbnailDpi(72, 180), "one inch wide: the DPI is the pixel width");
        Equal(300u, RailWindow.ThumbnailDpi(72, 360), "clamped at the top");
        Equal(300u, RailWindow.ThumbnailDpi(0, 180), "a zero-width page");
        Equal(8u, RailWindow.ThumbnailDpi(595, 0), "a box with no width yet");
        var px = 595 * RailWindow.ThumbnailDpi(595, 96) / 72.0;
        True(px is >= 90 and <= 96, $"an A4 page fills a 96 px box without overshooting it ({px})");
    }

    private static async Task AThumbnailNeverCancelsThePageRenderAsync()
    {
        var core = new FakeCore { PageCount = 2, BlockFirstRender = true };
        using var facade = new PdfDocumentFacade(core, new RecordingLogger());
        var session = (await facade.OpenAsync(new DocumentSource("sample.pdf", [1]))).Value!;
        var page = facade.RenderPageAsync(session.SessionId, 0, 144, false);
        await core.FirstRenderStarted.Task;
        var queuedPage = facade.RenderPageAsync(session.SessionId, 1, 144, false);
        var thumbnail = facade.RenderThumbnailAsync(session.SessionId, 1, 12);
        core.ReleaseFirstRender.Set();
        True((await page.WaitAsync(TimeSpan.FromSeconds(5))).IsSuccess, "the page render in flight");
        True((await queuedPage.WaitAsync(TimeSpan.FromSeconds(5))).IsSuccess, "a thumbnail of the same page must not discard the queued page render");
        var rendered = await thumbnail.WaitAsync(TimeSpan.FromSeconds(5));
        True(rendered.IsSuccess && rendered.Value!.PageIndex == 1, "the thumbnail is served too");
        True(core.RenderDpis.Contains(12u), "at the thumbnail's own resolution");
    }

    private static async Task ThumbnailsOfOnePageDoNotSupersedeEachOtherAsync()
    {
        var core = new FakeCore { PageCount = 1, BlockFirstRender = true };
        using var facade = new PdfDocumentFacade(core, new RecordingLogger());
        var session = (await facade.OpenAsync(new DocumentSource("sample.pdf", [1]))).Value!;
        // The rail and an Organize card can ask for one page at once.
        var rail = facade.RenderThumbnailAsync(session.SessionId, 0, 12);
        await core.FirstRenderStarted.Task;
        var card = facade.RenderThumbnailAsync(session.SessionId, 0, 30);
        core.ReleaseFirstRender.Set();
        True((await rail.WaitAsync(TimeSpan.FromSeconds(5))).IsSuccess, "the rail's thumbnail");
        True((await card.WaitAsync(TimeSpan.FromSeconds(5))).IsSuccess, "the card's thumbnail");
    }

    private static async Task AThumbnailForAReplacedSessionIsDiscardedAsync()
    {
        var core = new FakeCore { PageCount = 1, BlockFirstRender = true };
        using var facade = new PdfDocumentFacade(core, new RecordingLogger());
        var session = (await facade.OpenAsync(new DocumentSource("first.pdf", [1]))).Value!;
        var firstDocument = core.LastDocument!;
        var thumbnail = facade.RenderThumbnailAsync(session.SessionId, 0, 12);
        await core.FirstRenderStarted.Task;
        await facade.OpenAsync(new DocumentSource("second.pdf", [2]));
        True(!firstDocument.Disposed, "a document with a thumbnail in flight is not disposed under it");
        core.ReleaseFirstRender.Set();
        True((await thumbnail.WaitAsync(TimeSpan.FromSeconds(5))).IsDiscarded, "a thumbnail of the document left behind");
        True(firstDocument.Disposed, "the replaced document is disposed once its thumbnail lands");
        True(!(await facade.RenderThumbnailAsync(session.SessionId, 0, 12)).IsSuccess, "nor is one asked of it served");
    }

    private static async Task AThumbnailPastTheLastPageFailsAsync()
    {
        using var facade = new PdfDocumentFacade(new FakeCore { PageCount = 2 }, new RecordingLogger());
        var session = (await facade.OpenAsync(new DocumentSource("sample.pdf", [1]))).Value!;
        var result = await facade.RenderThumbnailAsync(session.SessionId, 2, 12);
        True(!result.IsSuccess && !result.IsDiscarded && result.Error is not null, "a row the document no longer has");
    }
}
