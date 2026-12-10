using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>
/// Which rendered thumbnail this is: the page's core <c>PageId</c>, the turn
/// it was drawn at and the DPI. The turn is in the key because it is the one
/// page edit that changes a page's picture: a turned page simply asks for
/// another key, and an undo of the turn finds the upright picture again.
/// </summary>
public readonly record struct ThumbnailKey(uint Page, uint Dpi, PageRotation Rotation = PageRotation.None);

/// <summary>
/// The window's page thumbnails, shared by the page rail and Organize (GTK
/// <c>app/thumbnails.rs</c>): rendered pictures kept by page and resolution,
/// so scrolling the rail back, or leaving Organize and coming back, does not
/// pay the core again.
/// </summary>
/// <remarks>
/// <para>
/// Keyed by the core's <c>PageId</c>, never by position: a move renumbers
/// every page after it, and a position-keyed picture would follow the slot
/// rather than the page. So a move, an insertion, a removal and their undo
/// and redo cost no picture at all. PageIds start over in every document, so
/// another document empties the cache. The rail and Organize ask for different resolutions, so they
/// never serve each other a picture; what they share is one byte budget and
/// one set of invalidation points.
/// </para>
/// <para>
/// A render is asked for on the UI thread and lands later. The generation is
/// what lets one that started before an edit see that it did and drop its
/// result instead of caching a stale picture under a key that still matches.
/// </para>
/// </remarks>
public sealed class ThumbnailCache<TImage>(long budgetBytes = ThumbnailCache.DefaultBudgetBytes) where TImage : class
{
    private readonly Dictionary<ThumbnailKey, Entry> _entries = [];
    private ulong _clock;

    /// <summary>The generation a render should carry, checked again by <see cref="Insert"/> when it lands.</summary>
    public ulong Generation { get; private set; }

    public int Count => _entries.Count;

    public long Bytes { get; private set; }

    public bool IsCurrent(ulong generation) => generation == Generation;

    /// <summary>The cached picture for <paramref name="key"/>, if any, marked as just used.</summary>
    public bool TryGet(ThumbnailKey key, out TImage image)
    {
        if (_entries.TryGetValue(key, out var entry))
        {
            entry.Used = ++_clock;
            image = entry.Image;
            return true;
        }
        image = null!;
        return false;
    }

    /// <summary>
    /// Stores a render that started at <paramref name="generation"/>, evicting
    /// least-recently-used pictures beyond the budget; false, storing nothing,
    /// when the cache has moved on since it started.
    /// </summary>
    public bool Insert(ThumbnailKey key, TImage image, long bytes, ulong generation)
    {
        if (!IsCurrent(generation)) return false;
        if (_entries.Remove(key, out var previous)) Bytes -= previous.Bytes;
        _entries[key] = new Entry(image, bytes) { Used = ++_clock };
        Bytes += bytes;
        // An entry larger than the whole budget is evicted with the rest
        // rather than looping: the render still reaches the screen.
        while (Bytes > budgetBytes && _entries.Count > 0)
        {
            var oldest = _entries.MinBy(pair => pair.Value.Used);
            _entries.Remove(oldest.Key);
            Bytes -= oldest.Value.Bytes;
        }
        return true;
    }

    /// <summary>Drops every picture and retires every render in flight: a content edit, an undo or redo, another document.</summary>
    public void Invalidate()
    {
        Generation++;
        _entries.Clear();
        Bytes = 0;
    }

    /// <summary>
    /// Drops every size and turn of one page — a retyped, restamped or
    /// refilled page — and retires renders in flight, which may have read it
    /// before the change.
    /// </summary>
    public void ForgetPage(uint page)
    {
        Generation++;
        foreach (var key in _entries.Keys.Where(key => key.Page == page).ToArray())
        {
            _entries.Remove(key, out var entry);
            Bytes -= entry!.Bytes;
        }
    }

    /// <summary>
    /// Retires renders in flight and keeps every picture — before a page edit
    /// or an undo rebuilds the preview: a cached picture is still its page, a
    /// render asked by position of the old layout may land as another page's.
    /// </summary>
    public void Retire() => Generation++;

    private sealed class Entry(TImage image, long bytes)
    {
        public TImage Image { get; } = image;
        public long Bytes { get; } = bytes;
        public ulong Used { get; set; }
    }
}

public static class ThumbnailCache
{
    /// <summary>
    /// 96 MiB, as GTK: well over what the rail and the Organize grid show at
    /// once, so leaving a view and coming back renders nothing.
    /// </summary>
    public const long DefaultBudgetBytes = 96L * 1024 * 1024;
}
