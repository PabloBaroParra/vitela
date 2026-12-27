using Pdf.Windows.Localization;

namespace Pdf.Windows.Facade;

/// <summary>
/// Page thumbnails for the page rail and Organize, rendered outside the
/// viewer's coalesced per-page queue.
/// </summary>
/// <remarks>
/// <see cref="RenderPageAsync"/> keeps one pending render per page and a
/// newer request discards the older: right for the viewer, where a newer
/// request means a newer zoom. The rail sits beside that viewer and asks for
/// the same pages, so sharing the slot would let a 12-DPI thumbnail discard
/// the page render the reader is waiting on. Each thumbnail is its own
/// request instead; the callers ask one at a time, nearest row first, and
/// drop what they no longer want themselves.
/// </remarks>
public sealed partial class PdfDocumentFacade
{
    public Task<RenderResult> RenderThumbnailAsync(string sessionId, uint pageIndex, uint dpi)
    {
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out var session))
            {
                return Task.FromResult(RenderResult.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "render_thumbnail", sessionId, pageIndex)));
            }

            if (pageIndex >= session.Document.PageCount)
            {
                return Task.FromResult(RenderResult.Failure(CreateError(I18n.T("error-document-changed"), PdfCoreError.PageIndexOutOfBounds, "render_thumbnail", sessionId, pageIndex)));
            }

            // Counted like any render, so the document is not disposed under it.
            session.InFlightRenders++;
            return RenderThumbnailAsync(session, pageIndex, dpi);
        }
    }

    private async Task<RenderResult> RenderThumbnailAsync(SessionEntry session, uint pageIndex, uint dpi)
    {
        RenderResult result;
        try
        {
            var bitmap = await Task.Run(() => _core.RenderPage(session.Document, pageIndex, dpi, false, hideAnnotations: false)).ConfigureAwait(false);
            result = RenderResult.Success(new RenderedPage(session.Id, pageIndex, 0, bitmap.Width, bitmap.Height, bitmap.Stride, bitmap.Rgba));
        }
        catch (PdfCoreException error)
        {
            result = RenderResult.Failure(MapError(error, "render_thumbnail", session.Id, pageIndex));
        }
        catch (Exception error)
        {
            result = RenderResult.Failure(MapUnexpected(error, "render_thumbnail", session.Id, pageIndex));
        }

        lock (_gate)
        {
            session.InFlightRenders--;
            if (session.Retired)
            {
                if (session.HasNoInFlightOperations)
                {
                    session.Dispose();
                }

                return RenderResult.Discarded();
            }

            return _currentSession == session ? result : RenderResult.Discarded();
        }
    }
}
