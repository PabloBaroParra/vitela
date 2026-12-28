using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;
using VirtualKey = Windows.System.VirtualKey;
using VirtualKeyModifiers = Windows.System.VirtualKeyModifiers;

namespace Pdf.Windows;

/// <summary>
/// Bring forward, Send backward, Bring to front and Send to back for the
/// selection (GTK #935), by four keys: the content while it is edited, from the
/// position card's Order row too, else the annotation, from its menu too.
/// Always offered: the page is asked when one is pressed, and the status line
/// says why nothing changed. The selection stays, so a press can be repeated.
/// </summary>
public sealed partial class MainWindow
{
    private Grid BuildOrderButtons()
    {
        var grid = new Grid { ColumnSpacing = 4, RowSpacing = 4 };
        for (var half = 0; half < 2; half++)
        {
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        }
        foreach (var to in Enum.GetValues<ContentRestack>())
        {
            var name = I18n.T(SelectionOrder.LabelKey(to));
            var button = new Button
            {
                Style = NamedStyle("EditTileButtonStyle"),
                Padding = new Thickness(6),
                HorizontalAlignment = HorizontalAlignment.Stretch,
                Content = new TextBlock { Text = name, TextTrimming = TextTrimming.CharacterEllipsis },
            };
            ToolTipService.SetToolTip(button, SelectionOrder.ShortcutLabel(to, PrintedKey) is { } key ? $"{name} ({key})" : name);
            RunOnPress(button, () => RestackSelectionAsync(to));
            Grid.SetColumn(button, (int)to % 2);
            Grid.SetRow(button, (int)to / 2);
            grid.Children.Add(button);
        }
        return grid;
    }

    private void InitializeOrderKeys()
    {
        foreach (var to in Enum.GetValues<ContentRestack>())
        {
            var (key, held) = SelectionOrder.Shortcut(to);
            var accelerator = new KeyboardAccelerator { Key = (VirtualKey)key, Modifiers = (VirtualKeyModifiers)held };
            accelerator.Invoked += async (_, args) =>
            {
                if (TextInputHasFocus() || IsPaletteOpen || !(QuickChangesAllowed && CanDuplicateContent || CanDuplicateAnnotation)) return;
                args.Handled = true;
                await (CanDuplicateContent ? RestackSelectionAsync(to) : RestackSelectedAnnotationAsync(to));
            };
            ShellRoot.KeyboardAccelerators.Add(accelerator);
        }
    }

    private async Task RestackSelectionAsync(ContentRestack to)
    {
        if (_session is not { } session || ClipboardSelection() is not { } selection) return;
        var several = _contentSelection is not null;
        SetBusy(true);
        try
        {
            var result = await _facade.RestackContentSelectionAsync(session.SessionId, selection, to);
            if (_session?.SessionId != session.SessionId) return;
            if (result.Value?.Refusal is { } refusal)
            {
                AnnotationStatus.Text = I18n.T(SelectionOrder.RefusalKey(refusal));
                return;
            }
            ClearSingleContentSelection();
            var done = I18n.T(SelectionOrder.DoneKey(to));
            await AfterContentSelectionEditAsync(selection,
                result.IsSuccess ? OperationResult<AnnotationState>.Success(result.Value!.State!) : OperationResult<AnnotationState>.Failure(result.Error!), done, keep: false);
            if (!result.IsSuccess || _session?.SessionId != session.SessionId
                || !_pageContent.TryGetValue(selection.PageIndex, out var state) || state.Content is not { } content) return;
            SelectContent(result.Value!.Members(content), several);
            AnnotationStatus.Text = done;
        }
        finally { SetBusy(false); }
    }

    private async Task RestackSelectedAnnotationAsync(ContentRestack to)
    {
        if (!CanDuplicateAnnotation || _session is not { } session || SelectedAnnotation is not { } selected) return;
        SetBusy(true);
        try
        {
            var result = await _facade.RestackAnnotationAsync(session.SessionId, selected.Id, to);
            if (_session?.SessionId != session.SessionId) return;
            if (result.Value?.State is { } state)
            {
                _annotationState = state;
                RedrawAnnotations();
            }
            AnnotationStatus.Text = !result.IsSuccess ? result.Error!.Message
                : I18n.T(result.Value!.Refusal is { } refusal ? SelectionOrder.RefusalKey(refusal) : SelectionOrder.DoneKey(to));
        }
        finally
        {
            SetBusy(false);
            RestoreAnnotationControls();
        }
    }

    /// <summary>The four ways as entries of the annotation's menu.</summary>
    private ContextMenuEntry[] AnnotationOrderEntries(bool enabled) =>
        [.. Enum.GetValues<ContentRestack>().Select(to => new ContextMenuEntry(I18n.T(SelectionOrder.LabelKey(to)), enabled,
            async () => await RestackSelectedAnnotationAsync(to), SelectionOrder.ShortcutLabel(to, PrintedKey)))];

    /// <summary>Selects <paramref name="members"/>: one alone as a click on it would, unless it was gathered.</summary>
    private void SelectContent(ContentSelection members, bool several)
    {
        if (members.IsEmpty) return;
        if (several || members.Count > 1) SetContentSelection(members);
        else if (members.Blocks is [var block]) SelectTextBlock(block);
        else if (members.Images is [var image])
        {
            _selectedContentImage = image;
            RedrawContentImageSelection();
        }
        else
        {
            _selectedContentPath = members.Paths[0];
            RedrawContentPathSelection();
        }
    }

    /// <summary>The character a key types without modifiers; a dead key's accent too.</summary>
    private static char PrintedKey(int key) => (char)(MapVirtualKey((uint)key, MapToCharacter) & 0xFFFF);

    private const uint MapToCharacter = 2;

    [DllImport("user32.dll", EntryPoint = "MapVirtualKeyW")]
    private static extern uint MapVirtualKey(uint code, uint mapType);
}
