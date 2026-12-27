using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The bar that floats beside text once a drag has selected it (GTK #768,
/// #868, #870): Copy, the three marks, Note, and under More, Find in document
/// and Edit text. All but Find run what the page's right-click menu runs. It
/// lives on Edit content's quick-action layer and is placed by the same idle
/// and the same rule (<c>MainWindow.QuickActions.cs</c>).
/// </summary>
public sealed partial class MainWindow
{
    private readonly List<Button> _selectionMarkButtons = [];

    /// <summary>The selection the bar was offered for. Any other selection, or none, hides it.</summary>
    private TextDrag? _selectionBarFor;

    private void BuildSelectionBar()
    {
        AutomationProperties.SetName(SelectionActionsBar, I18n.T("selection-actions"));
        Button Add(string label, string? tooltip = null)
        {
            var button = new Button
            {
                Content = label,
                Style = NamedStyle("EditTileButtonStyle"),
                Padding = new Thickness(8, 3, 8, 3),
                CornerRadius = new CornerRadius(7),
                // The page keeps the keyboard: Ctrl+C and Escape go on working.
                AllowFocusOnInteraction = false,
            };
            if (tooltip is not null) ToolTipService.SetToolTip(button, tooltip);
            SelectionActionsButtons.Children.Add(button);
            return button;
        }
        // Dismissing only hides the bar: the selection each action reads stays.
        RoutedEventHandler Runs(Func<int, Task> action) => async (_, _) =>
        {
            var page = SelectedTextPage();
            DismissSelectionBar();
            if (page is { } index) await action(index);
        };

        var copy = I18n.T("page-menu-copy");
        Add(copy, copy + " (Ctrl+C)").Click += Runs(_ => { CopySelectedDocumentText(); return Task.CompletedTask; });
        foreach (var kind in new[] { AnnotationKind.Highlight, AnnotationKind.Underline, AnnotationKind.Strikeout })
        {
            var mark = Add(AnnotationToolName(kind));
            mark.Click += Runs(page => MarkUpSelectedTextAsync(page, kind));
            _selectionMarkButtons.Add(mark);
        }
        var note = Add(AnnotationToolName(AnnotationKind.TextNote));
        note.Click += Runs(AddNoteToSelectedTextAsync);
        _selectionMarkButtons.Add(note);

        var find = new MenuFlyoutItem { Text = I18n.T("selection-find-in-document") };
        find.Click += async (_, _) => await FindSelectedTextAsync();
        var edit = new MenuFlyoutItem { Text = I18n.T("page-menu-edit-text") };
        edit.Click += Runs(EditSelectedTextAsync);
        var menu = new MenuFlyout { Items = { find, edit } };
        menu.Opening += (_, _) =>
        {
            // Search is exact, and a line break on the page is not a space: words from two lines would never be found.
            find.IsEnabled = CanvasIdle && _findDocumentButton.IsEnabled && SelectedTextLines().Count == 1;
            edit.IsEnabled = CanvasIdle && ContentEditButton.IsEnabled;
        };
        var more = Add("⋯", I18n.T("selection-more"));
        AutomationProperties.SetName(more, I18n.T("selection-more"));
        more.Flyout = menu;
    }

    /// <summary>A drag has ended: the bar follows what it selected, even when the page's text arrives later.</summary>
    private void OfferSelectionBar()
    {
        if (_textSelection is not { } drag || drag.Anchor == drag.Focus) return;
        _selectionBarFor = drag;
        ScheduleQuickActions();
    }

    /// <summary>Hides the bar until the next drag. False when it was not on screen.</summary>
    private bool DismissSelectionBar()
    {
        var shown = SelectionActionsBar.Visibility == Visibility.Visible;
        _selectionBarFor = null;
        SelectionActionsBar.Visibility = Visibility.Collapsed;
        return shown;
    }

    /// <summary>Re-places the bar after a scroll, a zoom or a redraw; costs nothing while none is offered.</summary>
    private void ScheduleSelectionBar()
    {
        if (_selectionBarFor is not null) ScheduleQuickActions();
    }

    private void RefreshSelectionBar()
    {
        var bar = SelectionActionsBar;
        var offered = _selectionBarFor is { } drag && _textSelection == drag;
        if (!SelectionBar.MayShow(offered, _textDragActive, _contentEditMode || _formEditMode, _armedAnnotation is not null, _organizing, _dialogOpen)
            || SelectedTextPage() is not { } page
            || SelectionBar.Around(SelectedTextLines()) is not { } bounds)
        {
            bar.Visibility = Visibility.Collapsed;
            return;
        }
        foreach (var button in _selectionMarkButtons) button.IsEnabled = CanvasIdle && AnnotationsArePicked;
        // One row where it fits; a narrow page view stacks it.
        foreach (var orientation in new[] { Orientation.Horizontal, Orientation.Vertical })
        {
            SelectionActionsButtons.Orientation = orientation;
            if (BesideOnLayer(bar, (uint)page, bounds) is not { } origin) break;
            if (bar.DesiredSize.Width > QuickActionsLayer.ActualWidth || bar.DesiredSize.Height > QuickActionsLayer.ActualHeight) continue;
            MoveOnLayer(bar, origin);
            return;
        }
        bar.Visibility = Visibility.Collapsed;
    }

    /// <summary>Opens Find with the selected words and searches the document for them.</summary>
    private async Task FindSelectedTextAsync()
    {
        var text = SelectedTextPage() is null ? null : SelectedText();
        DismissSelectionBar();
        if (text is null || !ShowFindFlyout()) return;
        SearchBox.Text = SelectionBar.Query(text);
        await RunSearchAsync();
    }
}
