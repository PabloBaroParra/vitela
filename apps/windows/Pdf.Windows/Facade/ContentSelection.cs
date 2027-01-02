namespace Pdf.Windows.Facade;

/// <summary>
/// A multi-item edit (B25 T-208): the members' own snapshots, which the core
/// records as one undo step.
/// </summary>
internal abstract record PdfCoreContentSelectionEdit(
    IReadOnlyList<PdfCoreContentTextRun> Runs,
    IReadOnlyList<PdfCoreContentImage> Images,
    IReadOnlyList<PdfCoreContentPath> Paths)
{
    public sealed record Move(IReadOnlyList<PdfCoreContentTextRun> Runs, IReadOnlyList<PdfCoreContentImage> Images,
        IReadOnlyList<PdfCoreContentPath> Paths, double Dx, double Dy) : PdfCoreContentSelectionEdit(Runs, Images, Paths);

    /// <summary>A box for every member: the runs', then the images', then the paths'.</summary>
    public sealed record Place(IReadOnlyList<PdfCoreContentTextRun> Runs, IReadOnlyList<PdfCoreContentImage> Images,
        IReadOnlyList<PdfCoreContentPath> Paths, IReadOnlyList<PdfCoreRect> Boxes) : PdfCoreContentSelectionEdit(Runs, Images, Paths);

    public sealed record Restack(IReadOnlyList<PdfCoreContentTextRun> Runs, IReadOnlyList<PdfCoreContentImage> Images,
        IReadOnlyList<PdfCoreContentPath> Paths, ContentRestack To) : PdfCoreContentSelectionEdit(Runs, Images, Paths);

    public sealed record Transform(IReadOnlyList<PdfCoreContentTextRun> Runs, IReadOnlyList<PdfCoreContentImage> Images,
        IReadOnlyList<PdfCoreContentPath> Paths, ContentTransform Change) : PdfCoreContentSelectionEdit(Runs, Images, Paths);

    /// <summary>One group of the members, or, not <paramref name="Together"/>, none of the groups they are in.</summary>
    public sealed record Group(IReadOnlyList<PdfCoreContentTextRun> Runs, IReadOnlyList<PdfCoreContentImage> Images,
        IReadOnlyList<PdfCoreContentPath> Paths, bool Together) : PdfCoreContentSelectionEdit(Runs, Images, Paths);

    public sealed record Remove(IReadOnlyList<PdfCoreContentTextRun> Runs, IReadOnlyList<PdfCoreContentImage> Images,
        IReadOnlyList<PdfCoreContentPath> Paths) : PdfCoreContentSelectionEdit(Runs, Images, Paths);
}

/// <summary>The ids of one group's items on a page.</summary>
internal sealed record PdfCoreContentGroup(IReadOnlyList<ulong> Runs, IReadOnlyList<ulong> Images, IReadOnlyList<ulong> Paths);

/// <summary>
/// What a marquee or SHIFT+click gathered on one page (B25 T-208): text
/// blocks, images and vector paths, moved and deleted together. A "table" is
/// one of these — its border paths plus the text inside them.
/// </summary>
/// <remarks>
/// Immutable: <see cref="Toggle(ContentTextBlock)"/> and its overloads return
/// a new selection, so a shell holding one never sees it change under a
/// pending await.
/// </remarks>
public sealed class ContentSelection
{
    private ContentSelection(uint pageIndex, IReadOnlyList<ContentTextBlock> blocks, IReadOnlyList<ContentImage> images,
        IReadOnlyList<ContentPath> paths)
        => (PageIndex, Blocks, Images, Paths) = (pageIndex, blocks, images, paths);

    public uint PageIndex { get; }
    public IReadOnlyList<ContentTextBlock> Blocks { get; }
    public IReadOnlyList<ContentImage> Images { get; }
    public IReadOnlyList<ContentPath> Paths { get; }

    public int Count => Blocks.Count + Images.Count + Paths.Count;
    public bool IsEmpty => Count == 0;

    /// <summary>
    /// The one member when it is an image and nothing else is selected — a
    /// selection the shell holds as a single image instead, so the Images
    /// card offers what a click on it would.
    /// </summary>
    public ContentImage? LoneImage => Images.Count == 1 && Blocks.Count == 0 && Paths.Count == 0 ? Images[0] : null;

    /// <summary>An empty selection on <paramref name="pageIndex"/>, to toggle members into.</summary>
    public static ContentSelection Empty(uint pageIndex) => new(pageIndex, [], [], []);

    /// <summary>
    /// Every item on the page whose box <em>touches</em> <paramref name="area"/>
    /// — intersects it, not only inside it (decided by the user 2026-10-28).
    /// <paramref name="blockBounds"/> is the box the shell draws for a block,
    /// which for a just-edited run is its own estimate.
    /// </summary>
    public static ContentSelection Gather(PageContent content, AnnotationRect area,
        Func<ContentTextBlock, AnnotationRect> blockBounds) =>
        new(content.PageIndex,
            [.. content.TextBlocks.Where(block => Touches(blockBounds(block), area))],
            [.. content.Images.Where(image => Touches(image.Bounds, area))],
            [.. content.Paths.Where(path => Touches(path.Bounds, area))]);

    /// <summary>Every member's box, a text block's as one: the blocks', then the images', then the paths'.</summary>
    public IReadOnlyList<AnnotationRect> Boxes =>
        [.. Blocks.Select(block => block.Bounds), .. Images.Select(image => image.Bounds), .. Paths.Select(path => path.Bounds)];

    /// <summary>
    /// The core's boxes for members placed at <paramref name="to"/>, in the
    /// order of <see cref="Boxes"/>. A block's runs travel together.
    /// </summary>
    internal IReadOnlyList<PdfCoreRect> CoreBoxes(IReadOnlyList<AnnotationRect> to)
    {
        var runs = Blocks.SelectMany((block, at) => block.Runs.Select(run =>
            new PdfCoreRect(run.Bounds.X + (to[at].X - block.Bounds.X), run.Bounds.Y + (to[at].Y - block.Bounds.Y), run.Bounds.Width, run.Bounds.Height)));
        return [.. runs, .. to.Skip(Blocks.Count).Select(box => new PdfCoreRect(box.X, box.Y, box.Width, box.Height))];
    }

    /// <summary>The union of every member's box, PDF space; <c>null</c> when empty.</summary>
    public AnnotationRect? Bounds(Func<ContentTextBlock, AnnotationRect> blockBounds)
    {
        var boxes = Blocks.Select(blockBounds).Concat(Images.Select(image => image.Bounds)).Concat(Paths.Select(path => path.Bounds)).ToArray();
        if (boxes.Length == 0) return null;
        var left = boxes.Min(box => box.X);
        var bottom = boxes.Min(box => box.Y);
        var right = boxes.Max(box => box.X + box.Width);
        var top = boxes.Max(box => box.Y + box.Height);
        return new AnnotationRect(left, bottom, right - left, top - bottom);
    }

    /// <summary>
    /// Whether all of <paramref name="block"/> is selected. By its runs: a
    /// member can be only part of what the page reads as one block.
    /// </summary>
    public bool Contains(ContentTextBlock block) => block.Runs.All(run => RunIds.Contains(run.Id));

    private HashSet<ulong> RunIds => _runIds ??= [.. Blocks.SelectMany(block => block.Runs).Select(run => run.Id)];
    private HashSet<ulong>? _runIds;
    private HashSet<ulong> ImageIds => _imageIds ??= [.. Images.Select(image => image.Id)];
    private HashSet<ulong>? _imageIds;
    private HashSet<ulong> PathIds => _pathIds ??= [.. Paths.Select(path => path.Id)];
    private HashSet<ulong>? _pathIds;
    public bool Contains(ContentImage image) => ImageIds.Contains(image.Id);
    public bool Contains(ContentPath path) => PathIds.Contains(path.Id);

    public bool Contains(ContentSelection other) => other.Blocks.All(Contains) && other.Images.All(Contains) && other.Paths.All(Contains);

    /// <summary>Whether any item is in both.</summary>
    public bool Overlaps(ContentSelection other) => RunIds.Overlaps(other.RunIds) || Images.Any(other.Contains) || Paths.Any(other.Contains);

    /// <summary>All of <paramref name="items"/> in, or all of them out when every one was in.</summary>
    public ContentSelection Toggle(ContentSelection items) => !Contains(items) ? With(items) : new(PageIndex, Without([.. items.Blocks]),
        [.. Images.Where(image => !items.Contains(image))], [.. Paths.Where(path => !items.Contains(path))]);

    public ContentSelection Toggle(ContentTextBlock block) => Contains(block)
        ? new(PageIndex, Without([block]), Images, Paths)
        : new(PageIndex, [.. Without([block]), block], Images, Paths);

    public ContentSelection Toggle(ContentImage image) => Contains(image)
        ? new(PageIndex, Blocks, [.. Images.Where(member => member.Id != image.Id)], Paths)
        : new(PageIndex, Blocks, [.. Images, image], Paths);

    public ContentSelection Toggle(ContentPath path) => Contains(path)
        ? new(PageIndex, Blocks, Images, [.. Paths.Where(member => member.Id != path.Id)])
        : new(PageIndex, Blocks, Images, [.. Paths, path]);

    /// <summary>These members and <paramref name="other"/>'s, each once; a block partly selected is then whole.</summary>
    public ContentSelection With(ContentSelection other)
    {
        ContentTextBlock[] blocks = [.. other.Blocks.Where(block => !Contains(block))];
        return new(PageIndex, [.. Without(blocks), .. blocks],
            [.. Images, .. other.Images.Where(image => !Contains(image))],
            [.. Paths, .. other.Paths.Where(path => !Contains(path))]);
    }

    private ContentTextBlock[] Without(ContentTextBlock[] blocks)
    {
        var gone = blocks.SelectMany(block => block.Runs).Select(run => run.Id).ToHashSet();
        return Keeping(Blocks, run => !gone.Contains(run.Id));
    }

    /// <summary>
    /// The same members as <paramref name="content"/> reads them now, matched
    /// by id — what a moved selection becomes once the page is re-read. A
    /// member the page no longer has drops out. Nothing is left once the page
    /// is <paramref name="renumbered"/>, by an edit that took a checkpoint: the
    /// ids would find a part of the selection, or other items.
    /// </summary>
    public ContentSelection Reread(PageContent content, bool renumbered) =>
        renumbered ? Empty(content.PageIndex) : Named(content, RunIds, ImageIds, PathIds);

    /// <summary>What <paramref name="content"/> holds by these ids.</summary>
    internal static ContentSelection Named(PageContent content, IReadOnlyCollection<ulong> runs, IReadOnlyCollection<ulong> images, IReadOnlyCollection<ulong> paths) =>
        new(content.PageIndex,
            Keeping(content.TextBlocks, run => runs.Contains(run.Id)),
            [.. content.Images.Where(image => images.Contains(image.Id))],
            [.. content.Paths.Where(path => paths.Contains(path.Id))]);

    private static ContentTextBlock[] Keeping(IEnumerable<ContentTextBlock> blocks, Func<ContentTextRun, bool> keep) =>
        [.. blocks.Select(block => block.Keeping(keep)).OfType<ContentTextBlock>()];

    /// <summary>
    /// The pending members of <paramref name="now"/> that <paramref name="before"/>
    /// did not have: what one paste added, even over an earlier one.
    /// </summary>
    public static ContentSelection AddedSince(PageContent before, PageContent now)
    {
        var known = before.TextRuns.Select(run => run.Id).Concat(before.Images.Select(image => image.Id)).Concat(before.Paths.Select(path => path.Id)).ToHashSet();
        bool Added(ulong id) => IsPendingId(id) && !known.Contains(id);
        return new(now.PageIndex,
            Keeping(now.TextBlocks, run => Added(run.Id)),
            [.. now.Images.Where(image => Added(image.Id))],
            [.. now.Paths.Where(path => Added(path.Id))]);
    }

    /// <summary>
    /// Whether <paramref name="id"/> names an item only a pending edit adds.
    /// Such an id is its edit's place in the queue, so an undo or redo can
    /// leave it naming nothing — or something else.
    /// </summary>
    public static bool IsPendingId(ulong id) => id >= PendingIdBase;

    /// <summary>pdf_edit::PENDING_ITEM_ID_BASE.</summary>
    private const ulong PendingIdBase = 1UL << 40;

    internal PdfCoreContentTextRun[] RunSources => [.. Blocks.SelectMany(block => block.Runs).Select(run => run.Source)];
    internal PdfCoreContentImage[] ImageSources => [.. Images.Select(image => image.Source)];
    internal PdfCoreContentPath[] PathSources => [.. Paths.Select(path => path.Source)];

    // Inclusive, so a hairline rule (a box of zero height) is caught by a
    // marquee that crosses it.
    private static bool Touches(AnnotationRect box, AnnotationRect area) =>
        box.X <= area.X + area.Width && area.X <= box.X + box.Width
        && box.Y <= area.Y + area.Height && area.Y <= box.Y + box.Height;
}
