using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The arrow keys move what a drag moves in the current mode (GTK #898): the
/// page content selected in Edit content, the field selected in Edit forms,
/// and otherwise the selected annotation. Each goes through its drag's door,
/// so it is refused where a drag is. With nothing selected the arrows go on
/// scrolling.
/// </summary>
/// <remarks>
/// A click on the page does not take the focus here (see
/// <c>MainWindow.CanvasPages.cs</c>), so it is often still on the button last
/// pressed: a plain button, which has no use for the arrows, gives them up.
/// </remarks>
public sealed partial class MainWindow
{
    /// <summary>What a press is for: presses still waiting never move something else.</summary>
    private sealed record NudgeTarget(string SessionId, string Mode, uint PageIndex, ulong Id, ulong ContentBase);

    /// <summary>Presses not moved yet: held down, the key repeats faster than an edit lands.</summary>
    private (double Right, double Down) _nudgeWaiting;
    private bool _nudging;

    private void InitializeNudge() => Content.PreviewKeyDown += (_, args) =>
    {
        if (SelectionNudge.Pressed(args.Key.ToString(), HeldShortcutModifiers()) is not { } step || !NudgeHasKeys() || SelectedForNudge() is not { } target) return;
        args.Handled = true;
        // Recording disables the toolbar, and a disabled button passes the focus on
        // to whatever comes next, a panel's divider included.
        if (!IsPageViewFocused()) FocusPageSlot((int)target.PageIndex, FocusState.Programmatic);
        _ = NudgeAsync(step);
    };

    private bool NudgeHasKeys()
    {
        // Home leaves the document as it was, behind it.
        if (EditorView.Visibility != Visibility.Visible || !CanPan() || _pointerDrag is not null || _formGeometryDrag is not null || ContentDragging || Content.XamlRoot is not { } root) return false;
        if (FocusManager.GetFocusedElement(root) is not DependencyObject focused || IsPageViewFocused()) return true;
        if (focused is not ButtonBase || focused is RadioButton) return false;
        // Not one in an open menu or flyout, which lives outside the window's own content.
        while (focused is not null && !ReferenceEquals(focused, Content)) focused = VisualTreeHelper.GetParent(focused);
        return focused is not null;
    }

    private NudgeTarget? SelectedForNudge()
    {
        if (_session is not { } session) return null;
        if (_contentEditMode)
            return SelectedGeometry() is { } content ? new(session.SessionId, "content" + content.Kind, content.PageIndex, 0, _contentBaseGeneration) : null;
        if (_formEditMode)
            return SelectedFormField is { Rect: not null } field ? new(session.SessionId, "field", field.PageIndex, field.Id, 0) : null;
        return SelectedAnnotation is { } annotation && AnnotationBounds(annotation) is not null && annotation.PageIndex < session.PageCount
            ? new(session.SessionId, "annotation", annotation.PageIndex, annotation.Id, 0) : null;
    }

    /// <summary>Moves the selection, and then again by whatever was pressed meanwhile.</summary>
    private async Task NudgeAsync((double Right, double Down) step)
    {
        // Another edit or a save is under way: the press is spent, not kept for later.
        if (!_nudging && _isBusy) return;
        _nudgeWaiting = (_nudgeWaiting.Right + step.Right, _nudgeWaiting.Down + step.Down);
        if (_nudging) return;
        _nudging = true;
        try
        {
            var target = SelectedForNudge();
            while (_nudgeWaiting != default && target is not null && target == SelectedForNudge())
            {
                step = _nudgeWaiting;
                _nudgeWaiting = default;
                if (!await NudgeOnceAsync(target, step)) return;
            }
        }
        finally
        {
            _nudging = false;
            _nudgeWaiting = default;
        }
    }

    /// <summary>False when the selection stayed where it was; the status line says why.</summary>
    private async Task<bool> NudgeOnceAsync(NudgeTarget target, (double Right, double Down) step)
    {
        var content = _contentEditMode ? SelectedGeometry() : null;
        var field = _formEditMode ? SelectedFormField : null;
        var annotation = SelectedAnnotation;
        if ((content?.Bounds ?? field?.Rect ?? AnnotationBounds(annotation!)) is not { } from) return false;
        if (SelectionNudge.Moved(from, step, _session!.Pages[(int)target.PageIndex]) is not { } to)
        {
            AnnotationStatus.Text = I18n.T("nudge-off-page");
            return false;
        }
        if (content is not null) return QuickChangesAllowed && await ApplyGeometryAsync(content, to, resize: false);
        if (field is null) return await ApplyEditAsync(new PdfCoreEdit.Move(annotation!.Id, to.X - from.X, to.Y - from.Y));
        if (!EditFormsButton.IsEnabled) return false;
        return await MoveFieldAsync(target.SessionId, field, from, to, corner: false);
    }
}
