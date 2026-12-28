using Pdf.Windows.Localization;

namespace Pdf.Windows.Facade;

/// <summary>
/// Groups of page items (GTK #940). The core keeps them on their items through
/// every edit, undo, redo and save; they are no edit themselves, so nothing is
/// left to save and no preview is rebuilt.
/// </summary>
public sealed partial class PdfDocumentFacade
{
    /// <summary>
    /// Makes one group of <paramref name="selection"/>, or lets go of every group
    /// it touches when not <paramref name="together"/>. Answers
    /// <paramref name="content"/>, the page as last read, with its groups now.
    /// </summary>
    public async Task<OperationResult<PageContent>> GroupContentSelectionAsync(string sessionId, PageContent content, ContentSelection selection, bool together)
    {
        var operation = together ? "group_content_selection" : "ungroup_content_selection";
        var edit = new PdfCoreContentSelectionEdit.Group(selection.RunSources, selection.ImageSources, selection.PathSources, together);
        OperationResult<PageContent> Unavailable() => OperationResult<PageContent>.Failure(
            CreateError(I18n.T("error-document-unavailable"), PdfCoreError.DocumentNotFound, operation, sessionId, content.PageIndex));
        await _documentChangeGate.WaitAsync().ConfigureAwait(false);
        try
        {
            SessionEntry session;
            lock (_gate)
            {
                if (!TryGetCurrentSession(sessionId, out session)) return Unavailable();
            }
            var groups = await Task.Run(() =>
            {
                _core.GroupContentSelection(session.Document, edit);
                return _core.ReadPageGroups(session.Document, content.PageIndex);
            }).ConfigureAwait(false);
            lock (_gate)
            {
                if (session.Retired || _currentSession != session) return Unavailable();
            }
            return OperationResult<PageContent>.Success(WithGroups(content, groups));
        }
        catch (PdfCoreException error)
        {
            return OperationResult<PageContent>.Failure(MapTextBlockError(error, operation, sessionId, content.PageIndex));
        }
        catch (Exception error)
        {
            return OperationResult<PageContent>.Failure(MapUnexpected(error, operation, sessionId, content.PageIndex));
        }
        finally
        {
            _documentChangeGate.Release();
        }
    }

    private static PageContent WithGroups(PageContent content, IReadOnlyList<PdfCoreContentGroup> groups) =>
        content with { Groups = [.. groups.Select(group => ContentSelection.Named(content, group.Runs, group.Images, group.Paths))] };
}
