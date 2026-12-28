using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// Ctrl+D in Edit content mode (GTK #852): a copy of the selected text, image,
/// shape or several items, a small step down and right on the same page. It is
/// a copy and a paste of a clip of its own, so it is one undo step, meets their
/// refusals, and leaves what Ctrl+C holds, here and on the system clipboard.
/// The copy becomes the selection, so repeating it cascades.
/// </summary>
public sealed partial class MainWindow
{
    private bool CanDuplicateContent => ContentClipboardReady && !_organizing && ClipboardSelection() is not null;

    private async Task DuplicateSelectedContentAsync()
    {
        if (!CanDuplicateContent || _session is not { } session || ClipboardSelection() is not { } selection
            || selection.PageIndex >= session.Pages.Count) return;
        await DuplicateContentAsync(selection, box => AnnotationDuplicate.Offset(box, session.Pages[(int)selection.PageIndex]));
    }

    /// <summary>Copies <paramref name="selection"/> on its own page, moved by what <paramref name="offset"/> answers for the copy's box.</summary>
    private async Task DuplicateContentAsync(ContentSelection selection, Func<AnnotationRect, (double Dx, double Dy)> offset)
    {
        if (_session is not { } session) return;
        // Holding the key repeats it: each copy waits for the one before.
        SetBusy(true);
        try
        {
            // Out of view, the page may have to be read again first.
            var before = await EnsurePageContentAsync(selection.PageIndex);
            if (_session?.SessionId != session.SessionId) return;
            var copied = await _facade.CopyContentSelectionAsync(session.SessionId, selection);
            if (_session?.SessionId != session.SessionId) return;
            if (!copied.IsSuccess)
            {
                AnnotationStatus.Text = copied.Error!.Message;
                return;
            }
            var box = copied.Value!.Bounds;
            var (dx, dy) = offset(box);
            var result = await _facade.PasteContentAsync(session.SessionId, selection.PageIndex, copied.Value, box.X + dx, box.Y + box.Height + dy);
            if (_session?.SessionId != session.SessionId) return;
            await AfterContentPasteAsync(selection.PageIndex, before, result);
            if (result.IsSuccess) AnnotationStatus.Text = I18n.T("edit-clipboard-duplicated", ("count", selection.Count));
        }
        finally
        {
            SetBusy(false);
        }
    }
}
