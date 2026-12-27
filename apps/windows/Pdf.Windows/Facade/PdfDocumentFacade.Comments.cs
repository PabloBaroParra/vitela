using Pdf.Windows.Localization;

namespace Pdf.Windows.Facade;

public sealed partial class PdfDocumentFacade
{
    /// <summary>
    /// Runs <paramref name="edit"/>, which deletes comments the opened file
    /// carried, as one undo step. Their pages paint such comments, so unlike an
    /// annotation the shell draws, the preview has to be rebuilt — now and on
    /// every later history step.
    /// </summary>
    internal async Task<OperationResult<AnnotationState>> RemoveFileCommentsAsync(string sessionId, PdfCoreEdit edit)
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
                    _core.ApplyEdit(session.Document, edit);
                    session.EditRevision++;
                    session.HasRecordedPreviewEdit = true;
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<AnnotationState>.Failure(MapError(error, operation, sessionId, null));
                }
            }
            return await RefreshPreviewAsync(session, operation, null).ConfigureAwait(false);
        }
        finally { _documentChangeGate.Release(); }
    }
}
