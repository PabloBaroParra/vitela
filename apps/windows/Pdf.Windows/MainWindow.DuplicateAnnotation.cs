using Microsoft.UI.Xaml.Input;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// Ctrl+D and the annotation menu's Duplicate (GTK #850): a copy of the
/// selected annotation a small step down and right, one undo step. The copy
/// becomes the selection, so repeating it cascades.
/// </summary>
public sealed partial class MainWindow
{
    /// <summary>One key for both: the content while it is edited, else the annotation.</summary>
    private async void Duplicate_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        if (TextInputHasFocus() || IsPaletteOpen || !(CanDuplicateContent || CanDuplicateAnnotation))
        {
            args.Handled = false;
            return;
        }
        args.Handled = true;
        await (CanDuplicateContent ? DuplicateSelectedContentAsync() : DuplicateSelectedAnnotationAsync());
    }

    private Annotation? SelectedAnnotation => _annotationState?.Annotations.SingleOrDefault(annotation => annotation.Id == _selectedAnnotationId);

    private bool CanDuplicateAnnotation => CanvasMenuOpen && CanvasIdle && AnnotationsArePicked && SelectedAnnotation is not null;

    private async Task DuplicateSelectedAnnotationAsync()
    {
        if (!CanDuplicateAnnotation || _session is not { } session || SelectedAnnotation is not { } original
            || AnnotationBounds(original) is not { } bounds || original.PageIndex >= session.Pages.Count) return;
        var (dx, dy) = AnnotationDuplicate.Offset(bounds, session.Pages[(int)original.PageIndex]);
        await DuplicateAnnotationAsync(original, dx, dy);
    }

    private async Task DuplicateAnnotationAsync(Annotation original, double dx, double dy)
    {
        if (_session is not { } session || _annotationState is null) return;
        var before = _annotationState.Annotations.Select(annotation => annotation.Id).ToHashSet();
        // Holding the key repeats it: each copy waits for the one before.
        SetBusy(true);
        try
        {
            if (!await ApplyEditAsync(new PdfCoreEdit.Duplicate(original.Id, dx, dy)) || _session?.SessionId != session.SessionId) return;
            // An undo still running can bring one back too; ids only grow, so the copy has the highest.
            if (_annotationState!.Annotations.Where(annotation => !before.Contains(annotation.Id)).MaxBy(annotation => annotation.Id) is not { } copy) return;
            if (_stampPreviews.TryGet(original.Id, out var preview)) _stampPreviews.Set(session.SessionId, copy.Id, preview!);
            _selectedAnnotationId = copy.Id;
            AnnotationStatus.Text = I18n.T("annotate-duplicated");
            RedrawAnnotations();
        }
        finally
        {
            SetBusy(false);
            RestoreAnnotationControls();
        }
    }
}
