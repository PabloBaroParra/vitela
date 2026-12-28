using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The position card's buttons (GTK #887, #889, #892, #894): center the selection
/// on the page; line several items up, space them evenly and make them one size. A press is one undo step, which the next
/// one on the same unsaved selection folds into, as a second drag does. A group is one item, and its sizes are left alone.
/// </summary>
public sealed partial class MainWindow
{
    private StackPanel? _alignRow, _distributeRow, _matchRow;
    private Button? _matchWidth, _matchHeight;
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
        yield return _distributeRow = ArrangeRow("edit-inspector-distribute",
            (ShellIcon.DistributeHorizontal, "edit-inspector-distribute-horizontal", () => DistributeSelectionAsync(horizontal: true)),
            (ShellIcon.DistributeVertical, "edit-inspector-distribute-vertical", () => DistributeSelectionAsync(horizontal: false)));
        yield return _matchRow = ArrangeRow("edit-inspector-match",
            (ShellIcon.MatchWidth, "edit-inspector-match-width", () => MatchSelectionAsync(width: true)),
            (ShellIcon.MatchHeight, "edit-inspector-match-height", () => MatchSelectionAsync(width: false)));
        (_matchWidth, _matchHeight) = (_arrangeButtons[^2], _arrangeButtons[^1]);
        yield return new StackPanel { Spacing = 4, Children = { EditHint(I18n.T("restack-order")), BuildOrderButtons() } };
        yield return BuildTransformRow();
        yield return BuildGroupRow();
    }

    private StackPanel ArrangeRow(string caption, params (ShellIcon Icon, string Name, Func<Task> Run)[] actions)
    {
        var buttons = new ToolbarPanel();
        foreach (var (icon, name, run) in actions)
        {
            var button = new Button { Style = NamedStyle("EditTileButtonStyle"), Padding = new Thickness(6) };
            ToolbarIcon(button, icon, I18n.T(name), size: EditIconSize, tint: IconTint.Accent);
            RunOnPress(button, run);
            buttons.Children.Add(button);
        }
        return new StackPanel { Spacing = 4, Children = { EditHint(I18n.T(caption)), buttons, ReasonHint() } };
    }

    /// <summary>Makes <paramref name="button"/> one of the card's: it runs beside no other work, once what is typed in a field is taken.</summary>
    private void RunOnPress(Button button, Func<Task> run)
    {
        // The press leaves the focus in the field, so a refused value stops it.
        button.AllowFocusOnInteraction = false;
        button.Click += async (_, _) =>
        {
            await _geometryCommit.ConfigureAwait(ConfigureAwaitOptions.ContinueOnCapturedContext | ConfigureAwaitOptions.SuppressThrowing);
            if (QuickChangesAllowed && await SettleGeometryAsync() && QuickChangesAllowed) await run();
        };
        _arrangeButtons.Add(button);
    }

    private void RefreshArrangeRows(GeometrySubject subject, bool editable, bool same)
    {
        var several = subject.Kind == QuickActionsSelection.Several ? _contentSelection : null;
        var rotation = _session!.Pages[(int)subject.PageIndex].Rotation;
        var units = several is null ? null : UnitsOf(several);
        var (width, height) = (LargestSide(units, width: true, rotation), LargestSide(units, width: false, rotation));
        _alignRow!.Visibility = several?.Count > 1 ? Visibility.Visible : Visibility.Collapsed;
        _distributeRow!.Visibility = several?.Count > 2 ? Visibility.Visible : Visibility.Collapsed;
        _matchRow!.Visibility = several is not null && MatchesOnceUngrouped(several, rotation) ? Visibility.Visible : Visibility.Collapsed;
        RefreshTransformRow(editable, same);
        foreach (var button in _arrangeButtons) button.IsEnabled = editable;
        _matchWidth!.IsEnabled = editable && width is not null;
        _matchHeight!.IsEnabled = editable && height is not null;
        ShowReason(_alignRow, units?.AlignRefusalKey);
        ShowReason(_distributeRow, units?.DistributeRefusalKey);
        ShowReason(_matchRow, width is null && height is null ? "group-match-needs-items" : null);
        RefreshGroupRow(editable);
    }

    /// <summary>Whether the row would have something to match with every group taken apart.</summary>
    private static bool MatchesOnceUngrouped(ContentSelection several, PageRotation rotation)
    {
        AnnotationRect[] sized = [.. several.Boxes.Skip(several.Blocks.Count)];
        return SelectionArrange.LargestSide(sized, width: true, rotation) is not null || SelectionArrange.LargestSide(sized, width: false, rotation) is not null;
    }

    private static TextBlock ReasonHint()
    {
        var hint = EditHint("");
        hint.TextWrapping = TextWrapping.Wrap;
        hint.Visibility = Visibility.Collapsed;
        return hint;
    }

    /// <summary>Greys an arrange row and says why under it, where a disabled button shows no tooltip; null leaves it as it is.</summary>
    private static void ShowReason(StackPanel row, string? key)
    {
        var (buttons, hint) = ((ToolbarPanel)row.Children[1], (TextBlock)row.Children[2]);
        hint.Text = key is null ? "" : I18n.T(key);
        hint.Visibility = key is null ? Visibility.Collapsed : Visibility.Visible;
        foreach (var button in buttons.Children.Cast<Button>())
        {
            if (key is not null) button.IsEnabled = false;
            AutomationProperties.SetHelpText(button, hint.Text);
        }
    }

    private ContentUnits UnitsOf(ContentSelection selection) => new(selection, GroupsOn(selection.PageIndex));

    private static double? LargestSide(ContentUnits? units, bool width, PageRotation rotation) =>
        units is null ? null : SelectionArrange.LargestSide(units.Resizable, width, rotation);

    private async Task CenterSelectionAsync(bool horizontal)
    {
        if (SelectedGeometry() is not { } subject) return;
        if (SelectionArrange.Centered(subject.Bounds, horizontal, _session!.Pages[(int)subject.PageIndex]) is { } to) await ApplyGeometryAsync(subject, to, resize: false);
        else AnnotationStatus.Text = I18n.T("edit-inspector-already-centered");
    }

    private async Task AlignSelectionAsync(AlignEdge edge)
    {
        if (SelectedGeometry() is not { Kind: QuickActionsSelection.Several } subject || _contentSelection is not { Count: > 1 } selection) return;
        var units = UnitsOf(selection);
        if (units.AlignRefusalKey is not null) return;
        if (units.Placed(boxes => SelectionArrange.Aligned(boxes, edge, _session!.Pages[(int)subject.PageIndex].Rotation)) is { } to)
            await PlaceSelectionAsync(subject.SessionId, selection, to, I18n.T("edit-inspector-aligned"));
        else AnnotationStatus.Text = I18n.T("edit-inspector-already-aligned");
    }

    private async Task DistributeSelectionAsync(bool horizontal)
    {
        if (SelectedGeometry() is not { Kind: QuickActionsSelection.Several } subject || _contentSelection is not { Count: > 2 } selection) return;
        var units = UnitsOf(selection);
        if (units.DistributeRefusalKey is not null) return;
        if (units.Placed(boxes => SelectionArrange.Distributed(boxes, horizontal, _session!.Pages[(int)subject.PageIndex].Rotation)) is { } to)
            await PlaceSelectionAsync(subject.SessionId, selection, to, I18n.T("edit-inspector-distributed"));
        else AnnotationStatus.Text = I18n.T("edit-inspector-already-distributed");
    }

    private async Task MatchSelectionAsync(bool width)
    {
        if (SelectedGeometry() is not { Kind: QuickActionsSelection.Several } subject || _contentSelection is not { } selection) return;
        var rotation = _session!.Pages[(int)subject.PageIndex].Rotation;
        var units = UnitsOf(selection);
        if (LargestSide(units, width, rotation) is not { } side) return;
        var boxes = selection.Boxes;
        AnnotationRect[] to = [.. boxes.Select((box, at) => at < selection.Blocks.Count || !units.IsLoose(at) ? box
            : selection.Images.ElementAtOrDefault(at - selection.Blocks.Count) is { Oblique: true } ? SelectionArrange.MatchedInProportion(box, side, width, rotation)
            : SelectionArrange.Matched(box, side, width, rotation))];
        if (to.SequenceEqual(boxes)) AnnotationStatus.Text = I18n.T("edit-inspector-already-matched");
        else if (side < BoxFrame.MinSidePt) AnnotationStatus.Text = I18n.T("edit-inspector-match-too-small");
        else await PlaceSelectionAsync(subject.SessionId, selection, to, I18n.T("edit-inspector-matched"));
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
