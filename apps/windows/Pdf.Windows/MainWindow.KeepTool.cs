using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Pdf.Windows.Localization;

namespace Pdf.Windows;

/// <summary>
/// "Keep tool selected" (GTK #836): an annotation tool stays armed after each
/// placement until another is picked, it is clicked again, or Escape. Off in
/// every new window, because a tool that stays armed turns the next stray drag
/// into another annotation.
/// </summary>
public sealed partial class MainWindow
{
    private readonly ToggleButton _keepToolButton = new();

    private void BuildKeepToolButton()
    {
        _keepToolButton.Content = I18n.T("annotate-keep-tool");
        AutomationProperties.SetName(_keepToolButton, I18n.T("annotate-keep-tool"));
        ToolTipService.SetToolTip(_keepToolButton, I18n.T("annotate-keep-tool-tooltip"));
    }

    /// <summary>After a placement. A drawn signature is armed for one click, so it is always released.</summary>
    private void ReleasePlacedTool()
    {
        if (_keepToolButton.IsChecked == true && _armedStampImage is null) return;
        _armedAnnotation = null;
        SyncAnnotationToolButtons();
    }

    /// <summary>Escape: gives up the armed tool and anything half drawn with it. False when none is armed.</summary>
    private bool DisarmOnEscape()
    {
        if (_armedAnnotation is null) return false;
        if (_pointerDrag is { Tool: not null } drag) CancelPagePointerGesture(drag.PageIndex);
        // Not Arm(null), which does nothing while the window is busy.
        _armedAnnotation = null;
        SyncAnnotationToolButtons();
        AnnotationStatus.Text = I18n.T("annotate-pointer-mode");
        return true;
    }
}
