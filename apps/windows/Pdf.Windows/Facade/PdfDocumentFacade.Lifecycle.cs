using Pdf.Windows.Localization;

namespace Pdf.Windows.Facade;

public sealed partial class PdfDocumentFacade
{
    // The shell calls a fully undone document clean only while its base is
    // still its file (GTK #900). Other facade clients retain the established
    // clean-after-full-Undo contract, which does not ask about the base.
    private bool HasLifecycleChanges(SessionEntry session) => _conservativeLifecycle
        ? session.DiffersFromFile(_core)
        : session.HasUnsavedEdits(_core);

    /// <summary>
    /// Something other than a save of this session — a compressed copy, extracted
    /// pages, a split part, a protected or signed copy that did not reopen — was
    /// written over the document's own file. The document is unsaved until it is
    /// saved, edited or not.
    /// </summary>
    public void OwnFileReplaced(string sessionId)
    {
        lock (_gate)
        {
            if (!TryGetCurrentSession(sessionId, out var session)) return;
            session.BaseIsFile = false;
            session.SavedRevision = null;
        }
    }

    /// <summary>Uses the same authoritative guard as Open and CreateBlank.</summary>
    public async Task<OperationResult<bool>> HasUnsavedChangesAsync(string sessionId)
    {
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out var session))
                    return OperationResult<bool>.Failure(CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, "unsaved_changes", sessionId, null));
                return OperationResult<bool>.Success(HasLifecycleChanges(session));
            }
        }
        catch (PdfCoreException error)
        {
            return OperationResult<bool>.Failure(MapError(error, "unsaved_changes", sessionId, null));
        }
        catch (Exception error)
        {
            return OperationResult<bool>.Failure(MapUnexpected(error, "unsaved_changes", sessionId, null));
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }
}
