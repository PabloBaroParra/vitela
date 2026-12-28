using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The position card's buttons (GTK #887, #889): center the selection on the
/// page, and line several items up. A press is one undo step, which the next
/// one on the same unsaved selection folds into, as a second drag does.
/// </summary>
public sealed partial class MainWindow
{
    private StackPanel? _alignRow;
    private readonly List<Button> _arrangeButtons = [];

    private IEnumerable<UIElement> BuildArrangeRows()
    {
        yield return ArrangeRow("edit-inspector-center",
            (ShellIcon.CenterHorizontal, "edit-inspector-center-horizontal", () => CenterSelectionAsync(horizontal: true)),
            (ShellIcon.CenterVertical, "edit-inspector-center-vertical", () => CenterSelectionAsync(horizontal: false)));
        yield return _alignRow = ArrangeRow("edit-inspector-align",
            (ShellIcon.AlignLeft, "edit-inspector-align-left", () => AlignSelectionAsync(AlignEdge.Left)),
            (ShellIcon.AlignCenter, "edit-inspector-align-center", () => AlignSelectionAsync(AlignEdge.Center)),
            (ShellIcon.AlignRight, "edit-inspector-align-right", () => AlignSelectionAsync(AlignEdge.Right)),
            (ShellIcon.AlignTop, "edit-inspector-align-top", () => AlignSelectionAsync(AlignEdge.Top)),
            (ShellIcon.AlignMiddle, "edit-inspector-align-middle", () => AlignSelectionAsync(AlignEdge.Middle)),
            (ShellIcon.AlignBottom, "edit-inspector-align-bottom", () => AlignSelectionAsync(AlignEdge.Bottom)));
    }

    private StackPanel ArrangeRow(string caption, params (ShellIcon Icon, string Name, Func<Task> Run)[] actions)
    {
        var buttons = new ToolbarPanel();
        foreach (var (icon, name, run) in actions)
        {
            var button = new Button { Style = NamedStyle("EditTileButtonStyle"), Padding = new Thickness(6), AllowFocusOnInteraction = false };
            ToolbarIcon(button, icon, I18n.T(name), size: EditIconSize, tint: IconTint.Accent);
            button.Click += async (_, _) =>
            {
                // The press leaves the focus in a field: what is typed there is taken, or refused, first. Never beside other work.
                await _geometryCommit.ConfigureAwait(ConfigureAwaitOptions.ContinueOnCapturedContext | ConfigureAwaitOptions.SuppressThrowing);
                if (QuickChangesAllowed && await SettleGeometryAsync() && QuickChangesAllowed) await run();
            };
            _arrangeButtons.Add(button);
            buttons.Children.Add(button);
        }
        return new StackPanel { Spacing = 4, Children = { EditHint(I18n.T(caption)), buttons } };
    }

    private void RefreshArrangeRows(GeometrySubject subject, bool editable)
    {
        _alignRow!.Visibility = subject.Kind == QuickActionsSelection.Several && _contentSelection!.Count > 1 ? Visibility.Visible : Visibility.Collapsed;
        foreach (var button in _arrangeButtons) button.IsEnabled = editable;
    }

    private async Task CenterSelectionAsync(bool horizontal)
    {
        if (SelectedGeometry() is not { } subject) return;
        if (SelectionArrange.Centered(subject.Bounds, horizontal, _session!.Pages[(int)subject.PageIndex]) is { } to) await ApplyGeometryAsync(subject, to, resize: false);
        else AnnotationStatus.Text = I18n.T("edit-inspector-already-centered");
    }

    private async Task AlignSelectionAsync(AlignEdge edge)
    {
        if (SelectedGeometry() is not { Kind: QuickActionsSelection.Several } subject || _contentSelection is not { Count: > 1 } selection) return;
        if (SelectionArrange.Aligned(selection.Boxes, edge, _session!.Pages[(int)subject.PageIndex].Rotation) is { } to)
            await PlaceSelectionAsync(subject.SessionId, selection, to, I18n.T("edit-inspector-aligned"));
        else AnnotationStatus.Text = I18n.T("edit-inspector-already-aligned");
    }

    private async Task PlaceSelectionAsync(string sessionId, ContentSelection selection, IReadOnlyList<AnnotationRect> to, string done)
    {
        SetBusy(true);
        try
        {
            var result = await _facade.PlaceContentSelectionAsync(sessionId, selection, to);
            if (_session?.SessionId != sessionId) return;
            // A checkpoint numbers the page afresh: the old ids would name other items.
            var same = result.IsSuccess && result.Value!.ContentBaseGeneration == _contentBaseGeneration;
            await AfterContentSelectionEditAsync(selection, result, done, keep: same);
        }
        finally { SetBusy(false); }
    }
}
