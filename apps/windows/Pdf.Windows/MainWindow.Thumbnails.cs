using Microsoft.UI.Xaml.Media.Imaging;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The page thumbnails the rail and Organize share (GTK <c>app/thumbnails.rs</c>):
/// where a picture is fetched, and every moment one goes stale.
/// </summary>
/// <remarks>
/// The moments, all of them here so neither view can miss one: another
/// document (<see cref="ResetPageThumbnails"/>), a content edit on a page
/// (<see cref="ForgetThumbnailAt"/>), a page edit the keys follow or cannot
/// (<see cref="MirrorPageEdit"/>), and an undo or redo, which says nothing of
/// what it moved and so resets.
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
        if (_session?.SessionId != sessionId || !_thumbnails.IsCurrent(generation) || result.IsDiscarded || result.IsEmpty) return default;
        if (!result.IsSuccess) return new(null, result.Error!.Message);
        var rendered = result.Value!;
        var bitmap = await MaterializeBitmapAsync(rendered);
        return _session?.SessionId == sessionId && _thumbnails.Insert(key, bitmap, (long)rendered.Width * rendered.Height * 4, generation)
            ? new(bitmap, null)
            : default;
    }

    /// <summary>The cache key for page <paramref name="index"/> at <paramref name="dpi"/>, or null past the last page.</summary>
    private ThumbnailKey? ThumbnailKeyAt(int index, uint dpi)
    {
        EnsurePageKeys();
        return _pageKeys.At(index) is { } page ? new ThumbnailKey(page, dpi) : null;
    }

    /// <summary>
    /// The safety net under the mirror: keys that no longer count the
    /// session's pages cannot say which page is which, so they start over.
    /// </summary>
    private void EnsurePageKeys()
    {
        var count = (int)(_session?.PageCount ?? 0);
        if (_pageKeys.Count != count) ResetPageThumbnails(count);
    }

    /// <summary>Forgets every picture and gives each of <paramref name="count"/> pages a new key.</summary>
    private void ResetPageThumbnails(int count)
    {
        _thumbnails.Invalidate();
        _pageKeys.Reset(count);
        foreach (var row in _railRows)
        {
            row.Shown = null;
            row.Failed = null;
        }
        ScheduleRailPass();
    }

    /// <summary>A content edit repainted page <paramref name="pageIndex"/>: every size of it goes.</summary>
    private void ForgetThumbnailAt(uint pageIndex)
    {
        if (_pageKeys.At((int)pageIndex) is not { } page) return;
        _thumbnails.ForgetPage(page);
        if (pageIndex < _railRows.Count) _railRows[(int)pageIndex].Shown = null;
        ScheduleRailPass();
    }

    /// <summary>Called just before a page edit: a render asked of the layout about to change must not be cached.</summary>
    private void BeginPageEditForThumbnails()
    {
        EnsurePageKeys();
        _thumbnails.Retire();
    }

    /// <summary>
    /// After a page edit the core accepted, leaving <paramref name="pageCount"/>
    /// pages: the keys follow the pages, and a turned page's pictures go. An
    /// edit they cannot follow, or one that left another count, resets them.
    /// </summary>
    private void MirrorPageEdit(PageEdit edit, uint pageCount)
    {
        if (_pageKeys.Apply(edit) is not { } change || _pageKeys.Count != pageCount)
        {
            ResetPageThumbnails((int)pageCount);
            return;
        }
        foreach (var page in change.Turned) _thumbnails.ForgetPage(page);
        ScheduleRailPass();
    }

    /// <summary>After an edit that failed, or one whose effect on the pages is not known.</summary>
    private void ResetPageThumbnails() => ResetPageThumbnails((int)(_session?.PageCount ?? 0));
}
