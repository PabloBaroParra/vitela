using Pdf.Windows.Localization;

namespace Pdf.Windows.Facade;

public sealed partial class PdfDocumentFacade
{
    /// <summary>Commit a color only if the annotation captured by the dialog still matches.</summary>
    public Task<OperationResult<AnnotationState>> RestyleAnnotationAsync(string sessionId, Annotation before, AnnotationColor color) =>
        ChangeLookAsync(sessionId, before, "annotate-color-stale", current => current.Color == color
            ? null : new PdfCoreEdit.Restyle(before.Id, new PdfCoreColor(color.R, color.G, color.B)));

    /// <summary>Commit an opacity, width or dash only if the annotation it was chosen for still matches.</summary>
    public Task<OperationResult<AnnotationState>> SetAnnotationStyleAsync(string sessionId, Annotation before, AnnotationStyle style) =>
        ChangeLookAsync(sessionId, before, "annotate-style-stale", current => current.Style == style
            ? null : new PdfCoreEdit.SetStyle(before.Id, style));

    /// <param name="edit">The edit that gives the annotation its new look, or null when it already has it.</param>
    private async Task<OperationResult<AnnotationState>> ChangeLookAsync(string sessionId, Annotation before, string staleKey, Func<Annotation, PdfCoreEdit?> edit)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out var session))
                    return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "annotation_style", sessionId, null));
                try
                {
                    var state = session.AnnotationState(_core);
                    var current = state.Annotations.SingleOrDefault(a => a.Id == before.Id);
                    if (current is null || (current with { Points = before.Points }) != before
                        || !current.Points.SequenceEqual(before.Points))
                        return OperationResult<AnnotationState>.Failure(CreateError(I18n.T(staleKey), PdfCoreError.UnsupportedOperation, "annotation_style", sessionId, before.PageIndex));
                    if (!state.EditingAllowed)
                        return OperationResult<AnnotationState>.Failure(CreateError(I18n.T("annotate-style-forbidden"), PdfCoreError.UnsupportedOperation, "annotation_style", sessionId, before.PageIndex));
                    if (edit(current) is not { } change) return OperationResult<AnnotationState>.Success(state);
                    _core.ApplyEdit(session.Document, change);
                    session.EditRevision++;
                    return OperationResult<AnnotationState>.Success(session.AnnotationState(_core));
                }
                catch (PdfCoreException error)
                {
                    return OperationResult<AnnotationState>.Failure(MapError(error, "annotation_style", sessionId, before.PageIndex));
                }
            }
        }
        finally { _documentChangeGate.Release(); }
    }
}
