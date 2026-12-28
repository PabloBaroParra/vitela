using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;
using VirtualKey = Windows.System.VirtualKey;
using VirtualKeyModifiers = Windows.System.VirtualKeyModifiers;

namespace Pdf.Windows;

/// <summary>
/// Group and Ungroup in Edit content (GTK #940), from the position card, the
/// page's menu and two keys, and the presses that take a whole group. A group
/// lasts while the document is open and changes nothing in it. The rules are
/// <see cref="ContentGroups"/>; the core keeps the groups on their items.
/// </summary>
public sealed partial class MainWindow
{
    private StackPanel? _groupRow;
    private Button[] _groupButtons = [];
    /// <summary>Why Group is greyed: a disabled button shows no tooltip.</summary>
    private TextBlock? _groupReason;

    private StackPanel BuildGroupRow()
    {
        var buttons = TextButtons(Enum.GetValues<GroupAct>().Select(act =>
        {
            var name = I18n.T(ContentGroups.LabelKey(act));
            return (name, name, $"{name} ({ContentGroups.Shortcut(act).Label})", (Func<Task>)(() => GroupSelectionAsync(act)));
        }));
        _groupButtons = [.. buttons.Children.Cast<Button>()];
        _groupReason = EditHint("");
        _groupReason.TextWrapping = TextWrapping.Wrap;
        return _groupRow = new StackPanel { Spacing = 4, Children = { EditHint(I18n.T("group-title")), buttons, _groupReason } };
    }

    private void RefreshGroupRow(bool editable)
    {
        var selection = ClipboardSelection();
        _groupRow!.Visibility = selection is null ? Visibility.Collapsed : Visibility.Visible;
        if (selection is null) return;
        foreach (var act in Enum.GetValues<GroupAct>())
        {
            var reason = GroupRefusal(act, selection);
            var button = _groupButtons[(int)act];
            button.IsEnabled = editable && reason is null;
            AutomationProperties.SetHelpText(button, reason ?? "");
            if (act == GroupAct.Group) (_groupReason!.Text, _groupReason.Visibility) = (reason ?? "", reason is null ? Visibility.Collapsed : Visibility.Visible);
        }
    }

    private void InitializeGroupKeys()
    {
        foreach (var act in Enum.GetValues<GroupAct>())
        {
            var shortcut = ContentGroups.Shortcut(act);
            var accelerator = new KeyboardAccelerator { Key = Enum.Parse<VirtualKey>(shortcut.Key), Modifiers = (VirtualKeyModifiers)shortcut.Modifiers };
            accelerator.Invoked += async (_, args) =>
            {
                if (TextInputHasFocus() || IsPaletteOpen || !QuickChangesAllowed || ClipboardSelection() is null) return;
                args.Handled = true;
                await GroupSelectionAsync(act);
            };
            ShellRoot.KeyboardAccelerators.Add(accelerator);
        }
    }

    /// <summary>Group and Ungroup as entries of the page's menu, while something is selected in Edit content.</summary>
    private ContextMenuEntry[] GroupEntries() => !QuickChangesAllowed || ClipboardSelection() is not { } selection ? [] :
        [.. Enum.GetValues<GroupAct>().Select(act =>
        {
            var reason = GroupRefusal(act, selection);
            return new ContextMenuEntry(I18n.T(ContentGroups.LabelKey(act)), reason is null, async () => await GroupSelectionAsync(act), ContentGroups.Shortcut(act).Label) { Reason = reason };
        })];

    private string? GroupRefusal(GroupAct act, ContentSelection selection) =>
        ContentGroups.RefusalKey(act, selection, GroupsOn(selection.PageIndex)) is { } key ? I18n.T(key) : null;

    /// <summary>The groups on a page, as far as it has been read: nothing on an unread one can be selected.</summary>
    private IReadOnlyList<ContentSelection> GroupsOn(uint pageIndex) =>
        _pageContent.TryGetValue(pageIndex, out var state) && state.Content is { } content ? content.Groups : [];

    /// <summary>Groups or ungroups the selection, which stays as it is, or says why not.</summary>
    private async Task GroupSelectionAsync(GroupAct act)
    {
        if (_session is not { } session || !QuickChangesAllowed || ClipboardSelection() is not { } selection) return;
        if (!_pageContent.TryGetValue(selection.PageIndex, out var state) || state.Content is not { } content) return;
        if (GroupRefusal(act, selection) is { } reason)
        {
            AnnotationStatus.Text = reason;
            return;
        }
        SetBusy(true);
        try
        {
            var result = await _facade.GroupContentSelectionAsync(session.SessionId, content, selection, act == GroupAct.Group);
            if (_session?.SessionId != session.SessionId) return;
            // Read anew meanwhile, the page brought its groups with it.
            if (result.IsSuccess && ReferenceEquals(state.Content, content)) state.Content = result.Value;
            AnnotationStatus.Text = result.IsSuccess ? I18n.T(ContentGroups.DoneKey(act), ("count", selection.Count)) : result.Error!.Message;
        }
        finally { SetBusy(false); }
    }

    /// <summary>
    /// A press on an item of a group takes hold of all of it: it is the selection
    /// from here on, and a drag moves it. An image selected on its own keeps the
    /// presses on it, whatever lies over it.
    /// </summary>
    private bool BeginGroupPress(PageSlot slot, string sessionId, PageContent content, AnnotationPoint point, PointerRoutedEventArgs? args, ContentHoverMember? member)
    {
        if (member is null || ContentGroups.GroupOf(Alone(content.PageIndex, member), content.Groups) is not { } whole) return false;
        if (_selectedContentImage is { } image && image.PageIndex == content.PageIndex && Contains(image.Bounds, point)
            && ContentGroups.GroupOf(ContentSelection.Empty(image.PageIndex).Toggle(image), content.Groups) is null) return false;
        SetContentSelection(whole);
        BeginSelectionGesture(slot, sessionId, content.PageIndex, SelectionGestureKind.Drag, point, args, null);
        return true;
    }

    /// <summary>A right click on an item of a group selects the group, unless it lands on the selection.</summary>
    private void SelectGroupAt(PageSlot slot, uint pageIndex, AnnotationPoint point)
    {
        if (!QuickChangesAllowed || GroupsOn(pageIndex) is not { Count: > 0 } groups || _pageContent[pageIndex].Content is not { } content) return;
        var reach = HandleReachPx / slot.Scale;
        if (ClipboardSelection() is { } held && held.PageIndex == pageIndex && held.Bounds(DrawnBounds) is { } bounds && Contains(Padded(bounds, reach), point)) return;
        if (ContentMemberAt(content, point, reach) is { } member && ContentGroups.GroupOf(Alone(pageIndex, member), groups) is { } whole) SetContentSelection(whole);
    }

    /// <summary>After an undo or redo brought back the rest of the group of the item selected: all of it is the selection.</summary>
    private void SelectWholeGroup()
    {
        if (_contentSelection is not null || ClipboardSelection() is not { } single
            || ContentGroups.GroupOf(single, GroupsOn(single.PageIndex)) is not { } whole) return;
        var status = AnnotationStatus.Text;
        SetContentSelection(whole);
        AnnotationStatus.Text = status;
    }

    private static ContentSelection Alone(uint pageIndex, ContentHoverMember member)
    {
        var none = ContentSelection.Empty(pageIndex);
        return member switch
        {
            { Image: { } image } => none.Toggle(image),
            { Block: { } block } => none.Toggle(block),
            { Path: { } path } => none.Toggle(path),
            _ => none,
        };
    }
}
