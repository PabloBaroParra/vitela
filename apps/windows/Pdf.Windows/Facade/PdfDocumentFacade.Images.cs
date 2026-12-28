using Pdf.Windows.Localization;

namespace Pdf.Windows.Facade;

public sealed partial class PdfDocumentFacade
{
    private enum ImageChange { Resize, Move, Bounds, Remove }

    /// <summary>Reads images with pending edits applied, serialized against document changes.</summary>
    public async Task<OperationResult<IReadOnlyList<ContentImage>>> PageImagesAsync(string sessionId, uint pageIndex, bool withTurns = false)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            SessionEntry session;
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                    return OperationResult<IReadOnlyList<ContentImage>>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "page_images", sessionId, pageIndex));
                if (!_core.ContentEditingAllowed(session.Document))
                    return OperationResult<IReadOnlyList<ContentImage>>.Failure(CreateError(I18n.T("refusal-content-forbidden"), PdfCoreError.UnsupportedOperation, "page_images", sessionId, pageIndex));
            }

            var (content, turns) = await Task.Run(() => (_core.ReadPageContent(session.Document, pageIndex),
                withTurns ? _core.ReadImageTurns(session.Document, pageIndex) : null)).ConfigureAwait(false);
            return OperationResult<IReadOnlyList<ContentImage>>.Success(
                [.. content.Images.Select(image => new ContentImage(image, sessionId, session.EditRevision, turns?.GetValueOrDefault(image.Id)))]);
        }
        catch (PdfCoreException error)
        {
            return OperationResult<IReadOnlyList<ContentImage>>.Failure(MapError(error, "page_images", sessionId, pageIndex));
        }
        catch (Exception error)
        {
            return OperationResult<IReadOnlyList<ContentImage>>.Failure(MapUnexpected(error, "page_images", sessionId, pageIndex));
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    /// <summary>Resizes one image at its existing origin, then refreshes the PDF preview.</summary>
    public Task<OperationResult<AnnotationState>> ResizeImageAsync(string sessionId, ContentImage image, double width, double height) =>
        ChangeImageAsync(sessionId, image, ImageChange.Resize, width, height);

    /// <summary>Moves one image in PDF space without changing its dimensions.</summary>
    public Task<OperationResult<AnnotationState>> MoveImageAsync(string sessionId, ContentImage image, double x, double y) =>
        ChangeImageAsync(sessionId, image, ImageChange.Move, x, y);

    /// <summary>
    /// Replaces an image's full bounds in one edit, for a corner drag that can
    /// move its origin as well as resize it.
    /// </summary>
    public Task<OperationResult<AnnotationState>> SetImageBoundsAsync(string sessionId, ContentImage image, AnnotationRect bounds) =>
        ChangeImageAsync(sessionId, image, ImageChange.Bounds, bounds.X, bounds.Y, bounds.Width, bounds.Height);

    /// <summary>Removes an existing image, retaining its original source for undo in the core.</summary>
    public Task<OperationResult<AnnotationState>> RemoveImageAsync(string sessionId, ContentImage image) =>
        ChangeImageAsync(sessionId, image, ImageChange.Remove);

    private async Task<OperationResult<AnnotationState>> ChangeImageAsync(string sessionId, ContentImage image, ImageChange change,
        double first = 0, double second = 0, double third = 0, double fourth = 0)
    {
        var move = change == ImageChange.Move;
        var remove = change == ImageChange.Remove;
        var boundsChange = change == ImageChange.Bounds;
        var operation = remove ? "remove_image" : move ? "move_image" : "resize_image";
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            SessionEntry session;
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, operation, sessionId, image.PageIndex));
                if (image.SessionId != sessionId || image.Revision != session.EditRevision)
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-changed"), PdfCoreError.UnsupportedOperation, operation, sessionId, image.PageIndex));
                if (!_core.ContentEditingAllowed(session.Document))
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("refusal-content-forbidden"), PdfCoreError.UnsupportedOperation, operation, sessionId, image.PageIndex));
                if (!remove && (!double.IsFinite(first) || !double.IsFinite(second)
                    || (boundsChange && (!double.IsFinite(third) || !double.IsFinite(fourth)))
                    || (!move && (boundsChange ? third <= 0 || fourth <= 0 : first <= 0 || second <= 0))))
                    return OperationResult<AnnotationState>.Failure(CreateError(move ? I18n.T("edit-image-position-invalid") : I18n.T("edit-image-size-invalid"), PdfCoreError.UnsupportedOperation, operation, sessionId, image.PageIndex));
                var bounds = image.Source.Bbox;
                var target = move ? bounds with { X = first, Y = second }
                    : boundsChange ? new PdfCoreRect(first, second, third, fourth)
                    : bounds with { Width = first, Height = second };
                if (!remove && bounds == target)
                    return OperationResult<AnnotationState>.Success(session.AnnotationState(_core));

                _core.ApplyEdit(session.Document, remove ? new PdfCoreEdit.RemoveImage(image.Source)
                    : move ? new PdfCoreEdit.MoveImage(image.Source, target) : new PdfCoreEdit.ResizeImage(image.Source, target));
                session.EditRevision++;
                session.HasRecordedPreviewEdit = true;
            }

            return await RefreshPreviewAsync(session, operation, image.PageIndex).ConfigureAwait(false);
        }
        catch (PdfCoreException error)
        {
            return OperationResult<AnnotationState>.Failure(MapError(error, operation, sessionId, image.PageIndex));
        }
        catch (Exception error)
        {
            return OperationResult<AnnotationState>.Failure(MapUnexpected(error, operation, sessionId, image.PageIndex));
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }
}
