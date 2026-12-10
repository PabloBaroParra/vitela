using Microsoft.UI.Xaml.Media.Imaging;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The page thumbnails the rail and Organize share (GTK <c>app/thumbnails.rs</c>):
/// where a picture is fetched, and the moments one goes stale.
/// </summary>
/// <remarks>
/// Keyed by the core's <c>PageId</c> and the page's turn, so a page edit —
/// move, insert, remove, turn — and its undo or redo cost no invalidation: a
/// moved page finds its picture under its id, a turned one asks for another
/// key. What is left: another document (<c>InstallDocumentView</c> empties
/// the cache, PageIds start over), a content edit on a page
/// (<see cref="ForgetThumbnailAt"/>), and an undo or redo that may have
/// undone content on pages whose positions it moved
/// (<see cref="ForgetThumbnailsAfterHistory"/>). Before every page edit and
/// history step <c>Retire</c> drops renders asked of the old layout.
/// </remarks>
public sealed partial class MainWindow
{
    private readonly record struct ThumbnailOutcome(WriteableBitmap? Bitmap, string? Error);

    /// <summary>
    /// The picture of page <paramref name="index"/> at <paramref name="key"/>:
    /// from the cache when it is there, otherwise rendered in the facade's
    /// thumbnail lane and cached. Neither a picture nor an error when the
    /// render was overtaken — another document, an edit, a newer layout.
    /// </summary>
    private async Task<ThumbnailOutcome> ThumbnailAsync(string sessionId, int index, ThumbnailKey key)
    {
        if (_thumbnails.TryGet(key, out var cached)) return new(cached, null);
        var generation = _thumbnails.Generation;
        var result = await _facade.RenderThumbnailAsync(sessionId, (uint)index, key.Dpi);
        if (!ThumbnailStillNames(sessionId, index, key, generation) || result.IsDiscarded || result.IsEmpty) return default;
        if (!result.IsSuccess) return new(null, result.Error!.Message);
        var rendered = result.Value!;
        var bitmap = await MaterializeBitmapAsync(rendered);
        return ThumbnailStillNames(sessionId, index, key, generation)
            && _thumbnails.Insert(key, bitmap, (long)rendered.Width * rendered.Height * 4, generation)
            ? new(bitmap, null)
            : default;
    }

    /// <summary>Whether position <paramref name="index"/> still holds the page, at the turn, the render was asked for.</summary>
    private bool ThumbnailStillNames(string sessionId, int index, ThumbnailKey key, ulong generation) =>
        _session?.SessionId == sessionId && _thumbnails.IsCurrent(generation) && ThumbnailKeyAt(index, key.Dpi) == key;

    /// <summary>The cache key for the page at <paramref name="index"/> drawn at <paramref name="dpi"/>, or null past the last page.</summary>
    private ThumbnailKey? ThumbnailKeyAt(int index, uint dpi) =>
        _session is { PageIds: { } ids, Pages: { } pages } && index >= 0 && index < ids.Count && index < pages.Count
            ? new ThumbnailKey(ids[index], dpi, pages[index].Rotation)
            : null;

    /// <summary>A content edit repainted page <paramref name="pageIndex"/>: every size and turn of it goes.</summary>
    private void ForgetThumbnailAt(uint pageIndex)
    {
        if (_session?.PageIds is not { } ids || pageIndex >= ids.Count) return;
        _thumbnails.ForgetPage(ids[(int)pageIndex]);
        ScheduleRailPass();
    }

    /// <summary>
    /// After an undo or redo in a session that has edited pages. Page edits
    /// alone keep every picture; content or form edits may have been undone
    /// on any page, and the positions that recorded them may have moved, so
    /// those empty the cache.
    /// </summary>
    private void ForgetThumbnailsAfterHistory(bool contentChanged)
    {
        if (contentChanged) _thumbnails.Invalidate();
        else _thumbnails.Retire();
        ScheduleRailPass();
    }
}
