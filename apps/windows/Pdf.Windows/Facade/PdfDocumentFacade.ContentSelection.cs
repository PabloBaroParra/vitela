using Pdf.Windows.Localization;

namespace Pdf.Windows.Facade;

/// <summary>
/// Multi-item selections (B25 T-208): what a marquee or SHIFT+click gathers
/// on one page, moved or deleted as one undo step. The core folds a
/// selection dragged again into the step already queued.
/// </summary>
public sealed partial class PdfDocumentFacade
{
    /// <summary>Moves every member of <paramref name="selection"/> by the same offset, in PDF points.</summary>
    public Task<OperationResult<AnnotationState>> MoveContentSelectionAsync(string sessionId, ContentSelection selection,
        double dx, double dy)
    {
        if (!double.IsFinite(dx) || !double.IsFinite(dy))
        {
            return Task.FromResult(OperationResult<AnnotationState>.Failure(CreateError(I18n.T("selection-offsets-not-finite"),
                PdfCoreError.UnsupportedOperation, "move_content_selection", sessionId, selection.PageIndex)));
        }
        var edit = new PdfCoreContentSelectionEdit.Move(selection.RunSources, selection.ImageSources, selection.PathSources, dx, dy);
        return WriteContentBatchAsync(sessionId, selection.PageIndex, "move_content_selection",
            document => _core.ApplyContentSelectionEdit(document, edit));
    }

    /// <summary>Gives every member its own box, in the order of <see cref="ContentSelection.Boxes"/>, as one undo step.</summary>
    public Task<OperationResult<AnnotationState>> PlaceContentSelectionAsync(string sessionId, ContentSelection selection, IReadOnlyList<AnnotationRect> to)
    {
        var edit = new PdfCoreContentSelectionEdit.Place(selection.RunSources, selection.ImageSources, selection.PathSources, selection.CoreBoxes(to));
        return WriteContentBatchAsync(sessionId, selection.PageIndex, "place_content_selection",
            document => _core.ApplyContentSelectionEdit(document, edit));
    }

    /// <summary>
    /// Sends <paramref name="selection"/> elsewhere in what its page paints over
    /// what. A refusal is a successful answer: nothing was recorded, and it says why.
    /// </summary>
    public async Task<OperationResult<ContentRestacked>> RestackContentSelectionAsync(string sessionId, ContentSelection selection, ContentRestack to)
    {
        var edit = new PdfCoreContentSelectionEdit.Restack(selection.RunSources, selection.ImageSources, selection.PathSources, to);
        PdfCoreRestackOutcome? outcome = null;
        var result = await WriteContentBatchAsync(sessionId, selection.PageIndex, "restack_content_selection", document =>
        {
            outcome = _core.RestackContentSelection(document, edit);
            // Leaves the session as unedited as the core did.
            if (outcome.Refusal is { } refusal) throw new PdfCoreException(PdfCoreError.UnsupportedOperation, refusal.ToString());
        }).ConfigureAwait(false);
        if (outcome?.Refusal is not null) return OperationResult<ContentRestacked>.Success(new(outcome, state: null));
        return result.IsSuccess ? OperationResult<ContentRestacked>.Success(new(outcome!, result.Value)) : OperationResult<ContentRestacked>.Failure(result.Error!);
    }

    /// <summary>Removes every member of <paramref name="selection"/>.</summary>
    public Task<OperationResult<AnnotationState>> RemoveContentSelectionAsync(string sessionId, ContentSelection selection)
    {
        var edit = new PdfCoreContentSelectionEdit.Remove(selection.RunSources, selection.ImageSources, selection.PathSources);
        return WriteContentBatchAsync(sessionId, selection.PageIndex, "remove_content_selection",
            document => _core.ApplyContentSelectionEdit(document, edit));
    }
}
