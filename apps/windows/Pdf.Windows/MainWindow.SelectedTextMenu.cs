using Microsoft.UI.Xaml;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// What the page's right-click menu offers for selected text (GTK #766, #862,
/// #864): mark it up, leave a note beside it, or edit it. Each entry checks
/// again when it runs, because the menu can outlive what it was opened on.
/// </summary>
public sealed partial class MainWindow
{
    private bool CanvasIdle => !_isBusy && !_organizeBusy && !_dialogOpen;

    /// <summary>The page with selected text, while no mode owns the page.</summary>
    private int? SelectedTextPage() =>
        !_contentEditMode && !_formEditMode && SelectedText() is { Length: > 0 } ? _textSelection?.PageIndex : null;

    /// <summary>The selection's lines, first to last, in PDF page space.</summary>
    private IReadOnlyList<AnnotationRect> SelectedTextLines() =>
        _textSelection is { } drag && ResolveCaretRange(drag) is (var characters, var anchor, var focus)
            ? [.. characters.RectsIn(anchor, focus).Select(rect => new AnnotationRect(rect.XPt, rect.YPt, rect.WidthPt, rect.HeightPt))]
            : [];

    /// <summary>The selected text's section of page <paramref name="pageIndex"/>'s menu; empty without a selection there.</summary>
    private IReadOnlyList<ContextMenuEntry> SelectedTextEntries(int pageIndex)
    {
        if (SelectedTextPage() != pageIndex) return [];
        var annotates = CanvasIdle && AnnotationsArePicked;
        ContextMenuEntry Markup(AnnotationKind kind) =>
            new(AnnotationToolName(kind), annotates, async () => await MarkUpSelectedTextAsync(pageIndex, kind));
        return
        [
            Markup(AnnotationKind.Highlight),
            Markup(AnnotationKind.Underline),
            Markup(AnnotationKind.Strikeout),
            new(I18n.T("page-menu-add-note"), annotates, async () => await AddNoteToSelectedTextAsync(pageIndex)),
            new(I18n.T("page-menu-edit-text"), CanvasIdle && ContentEditButton.IsEnabled, async () => await EditSelectedTextAsync(pageIndex)),
        ];
    }

    /// <summary>
    /// One mark per selected line, each its own undo step. The last one ends
    /// selected, ready to restyle or delete, and the text selection is dropped
    /// so a second click cannot stack the same marks again.
    /// </summary>
    private async Task MarkUpSelectedTextAsync(int pageIndex, AnnotationKind kind)
    {
        if (SelectedTextPage() != pageIndex || !CanvasIdle || !AnnotationsArePicked || _session is not { } session) return;
        var lines = SelectedTextLines();
        var known = _annotationState!.Annotations.Select(annotation => annotation.Id).ToHashSet();
        var color = new PdfCoreColor(DefaultAnnotationColor.R, DefaultAnnotationColor.G, DefaultAnnotationColor.B);
        var applied = true;
        SetBusy(true);
        try
        {
            foreach (var line in lines)
            {
                applied = await ApplyEditAsync(new PdfCoreEdit.Add((PdfCoreAnnotationKind)kind, (uint)pageIndex,
                    new PdfCoreRect(line.X, line.Y, line.Width, line.Height), color));
                if (!applied || _session?.SessionId != session.SessionId) break;
            }
        }
        finally
        {
            SetBusy(false);
            if (_session?.SessionId == session.SessionId)
            {
                // Whatever was added is there to undo, even when a later line was refused.
                if (_annotationState?.Annotations.LastOrDefault(annotation => !known.Contains(annotation.Id)) is { } added)
                {
                    _selectedAnnotationId = added.Id;
                    _textSelection = null;
                    RedrawSelection();
                }
            }
            RestoreAnnotationControls();
        }
        if (_session?.SessionId != session.SessionId) return;
        RedrawAnnotations();
        if (applied) AnnotationStatus.Text = I18n.T("annotate-markup-applied", ("tool", AnnotationToolName(kind)));
    }

    /// <summary>The Note tool's own dialog, for a note at the end of the selection's last line.</summary>
    private async Task AddNoteToSelectedTextAsync(int pageIndex)
    {
        if (SelectedTextPage() != pageIndex || !CanvasIdle || !AnnotationsArePicked) return;
        if (SelectedTextLines() is not [.., var last]) return;
        var rect = SelectedTextMarks.NoteAfter(last, _session!.Pages[pageIndex]);
        await PlaceTextNoteAsync((uint)pageIndex, new PdfCoreRect(rect.X, rect.Y, rect.Width, rect.Height));
    }

    /// <summary>Turns Edit content on and opens its editor over the text the selection starts on.</summary>
    private async Task EditSelectedTextAsync(int pageIndex)
    {
        if (SelectedTextPage() != pageIndex || !CanvasIdle) return;
        if (SelectedTextLines() is not [var first, ..]) return;
        if (!ArmPaletteToggle("Edit", ContentEditButton, ContentEditButton_Click)) return;
        await OpenContentEditorAsync((uint)pageIndex, SelectedTextMarks.Start(first));
    }
}
