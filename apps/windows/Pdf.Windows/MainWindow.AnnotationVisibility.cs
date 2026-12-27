using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// Show annotations (GTK #904): takes every annotation off the pages, for
/// reading a marked-up document without its markup. The overlay stops drawing
/// the session's own, and the pages render without those the file carries.
/// It is the window's setting, so a tab switch keeps it, and it never touches
/// the document. Whatever arms, makes or selects an annotation shows them again.
/// </summary>
public sealed partial class MainWindow
{
    private bool _annotationsHidden;
    private readonly ToggleMenuFlyoutItem _showAnnotationsItem = new() { IsChecked = true };

    private void AddShowAnnotationsTo(MenuFlyout zoomMenu)
    {
        _showAnnotationsItem.Text = I18n.T("view-show-annotations");
        _showAnnotationsItem.KeyboardAcceleratorTextOverride = ShellShortcuts.ShowAnnotations.Label;
        _showAnnotationsItem.Click += (_, _) => ToggleAnnotationsShown();
        zoomMenu.Items.Add(new MenuFlyoutSeparator());
        zoomMenu.Items.Add(_showAnnotationsItem);
    }

    private void ShowAnnotations_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        if (!IsPaletteOpen) args.Handled = ToggleAnnotationsShown();
    }

    /// <summary>Shows or hides them where they are on screen, and says which; false elsewhere.</summary>
    private bool ToggleAnnotationsShown()
    {
        var acts = _session is not null && !_isBusy && !_organizing && !_dialogOpen && EditorView.Visibility == Visibility.Visible;
        if (acts)
        {
            SetAnnotationsHidden(!_annotationsHidden);
            AnnotationStatus.Text = _annotationsHidden
                ? I18n.T("view-annotations-hidden", ("keys", ShellShortcuts.ShowAnnotations.Label))
                : I18n.T("view-annotations-shown");
        }
        // The item checks itself when clicked, whether or not that did anything.
        _showAnnotationsItem.IsChecked = !_annotationsHidden;
        return acts;
    }

    private void SetAnnotationsHidden(bool hidden)
    {
        if (_annotationsHidden == hidden) return;
        _annotationsHidden = hidden;
        _showAnnotationsItem.IsChecked = !hidden;
        if (hidden)
        {
            // Nothing may act on an annotation nobody can see.
            _armedAnnotation = null;
            _pointerDrag = null;
            _selectedAnnotationId = null;
            SyncAnnotationToolButtons();
            UpdateAnnotationControls(_annotationState);
        }
        RedrawAnnotations();
        for (var index = 0; index < _slots.Count; index++)
        {
            var slot = _slots[index];
            slot.Render.DropBitmap();
            slot.Tiles.Clear();
            // A page about to render keeps its picture until the new one
            // lands; any other would keep the old one for good.
            if (!_renderWindow.Contains(index)) slot.Image.Source = null;
        }
        if (_slots.Count > 0) UpdateViewport(intermediate: false);
    }
}
