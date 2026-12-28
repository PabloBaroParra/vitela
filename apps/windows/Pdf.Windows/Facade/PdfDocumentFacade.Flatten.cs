using Pdf.Windows.Localization;

namespace Pdf.Windows.Facade;

/// <summary>A copy whose annotations are part of its pages, and what became of them.</summary>
/// <param name="Bytes">The PDF to write.</param>
/// <param name="Flattened">The annotations drawn into their page; none is not a failure.</param>
/// <param name="KeptWithoutAppearance">Those kept because nothing could draw them.</param>
/// <param name="Signed">Whether the document carried a signature, which the copy breaks.</param>
public sealed record FlattenedCopy(byte[] Bytes, uint Flattened, uint KeptWithoutAppearance, bool Signed)
{
    /// <summary>What the status line says once the copy is on disk (GTK's <c>flatten_summary</c>).</summary>
    public string Summary(string path)
    {
        var summary = Flattened == 0
            ? I18n.T("flatten-summary-none", ("path", path))
            : I18n.T("flatten-summary", ("count", Flattened), ("path", path));
        if (KeptWithoutAppearance > 0) summary += " " + I18n.T("flatten-kept-without-appearance", ("count", KeptWithoutAppearance));
        return Signed ? summary + " " + I18n.T("flatten-signed-note") : summary;
    }
}

/// <summary>Flattens the annotations into a copy (GTK #917); the session stays as it was.</summary>
public sealed partial class PdfDocumentFacade
{
    /// <summary>Why this session cannot be flattened, or <c>null</c> when it can: asked before a destination is.</summary>
    public async Task<OperationResult<string?>> FlattenRefusalAsync(string sessionId) =>
        await FlattenAsync(sessionId, FlattenRefusal).ConfigureAwait(false);

    public async Task<OperationResult<FlattenedCopy>> FlattenedCopyAsync(string sessionId) =>
        await FlattenAsync(sessionId, _core.FlattenedCopy).ConfigureAwait(false);

    private string? FlattenRefusal(IPdfCoreDocument document)
    {
        // Asked first: content editing also refuses a document whose
        // encryption cannot be rewritten, in words about its permissions.
        if (!_core.FullRewriteAllowed(document)) return I18n.T("flatten-rewrite-blocked");
        if (!_core.ContentEditingAllowed(document)) return I18n.T("refusal-content-forbidden");
        return _core.AnnotationEditingAllowed(document) ? null : I18n.T("drop-annotation-forbidden");
    }

    private async Task<OperationResult<T>> FlattenAsync<T>(string sessionId, Func<IPdfCoreDocument, T> ask)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            SessionEntry session;
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session))
                {
                    return OperationResult<T>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "flatten", sessionId, null));
                }
            }
            return OperationResult<T>.Success(await Task.Run(() => ask(session.Document)).ConfigureAwait(false));
        }
        catch (PdfCoreException error)
        {
            return OperationResult<T>.Failure(MapError(error, "flatten", sessionId, null));
        }
        catch (Exception error)
        {
            return OperationResult<T>.Failure(MapUnexpected(error, "flatten", sessionId, null));
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }
}
