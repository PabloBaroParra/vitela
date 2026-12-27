using Pdf.Windows.Localization;

namespace Pdf.Windows.Facade;

public sealed partial class PdfDocumentFacade
{
    /// <summary>
    /// Deletes a comment the opened file carried, its replies with it, as one
    /// undo step. The page itself paints such a comment, so unlike an
    /// annotation the shell draws, its preview has to be rebuilt — now and on
    /// every later history step.
    /// </summary>
    public async Task<OperationResult<AnnotationState>> RemoveFileCommentAsync(string sessionId, ulong annotationId, uint pageIndex)
    {
        const string operation = "comment_remove";
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            SessionEntry session;
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, operation, sessionId, null));
                try
                {
                    _core.ApplyEdit(session.Document, new PdfCoreEdit.Remove(annotationId));
                    session.EditRevision++;
                    session.HasRecordedPreviewEdit = true;
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<AnnotationState>.Failure(MapError(error, operation, sessionId, null));
                }
            }
            return await RefreshPreviewAsync(session, operation, pageIndex).ConfigureAwait(false);
        }
        finally { _documentChangeGate.Release(); }
    }
}
