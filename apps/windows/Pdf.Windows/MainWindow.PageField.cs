using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;
using Windows.System;

namespace Pdf.Windows;

/// <summary>
/// The toolbar's page number field and zoom presets (GTK #733). The field
/// reads the first page on screen; typing a number there and pressing Enter
/// goes to that page. <see cref="PageFieldInput"/> decides what each key and
/// scroll does; this partial only moves text and focus. Ctrl+L selects the
/// field; Ctrl+G keeps opening the Go to page dialog.
/// </summary>
public sealed partial class MainWindow
{
    private readonly PageFieldInput _pageFieldInput = new();

    /// <summary>The viewport walk's report: the total always, the page unless a number is being typed.</summary>
    private void ShowPageInField(int pageIndex, int pageCount)
    {
        PageTotal.Text = I18n.T("editor-page-of", ("total", pageCount));
        if (_pageFieldInput.Scrolled(pageIndex, PageField.Text) is { } text) PageField.Text = text;
    }

    private void ClearPageField()
    {
        PageField.Text = "";
        PageTotal.Text = "";
    }

    /// <summary>Ctrl+L: the field focused with its number selected, only where it is on screen.</summary>
    private void PageField_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        if (IsPaletteOpen) return;
        args.Handled = FocusPageField();
    }

    /// <summary>Selects the field's number so the first digit typed replaces it; false when it is off or hidden.</summary>
    private bool FocusPageField()
    {
        if (!PageField.IsEnabled || EditorView.Visibility != Visibility.Visible) return false;
        if (!PageField.Focus(FocusState.Keyboard)) return false;
        PageField.SelectAll();
        return true;
    }

    private void PageField_GotFocus(object sender, RoutedEventArgs e) => _pageFieldInput.Focus(true);

    /// <summary>A click elsewhere ends the typing too, and leaves no stray number.</summary>
    private void PageField_LostFocus(object sender, RoutedEventArgs e)
    {
        var text = _pageFieldInput.Left(_firstVisiblePage);
        if (_session is { PageCount: > 0 } && _slots.Count > 0) PageField.Text = text;
    }

    private void PageField_PreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        switch (e.Key)
        {
            case VirtualKey.Enter:
                e.Handled = true;
                var outcome = _pageFieldInput.Commit(PageField.Text, _slots.Count, _firstVisiblePage);
                if (outcome.GoTo is { } index) NavigateFromToolbar(index);
                FinishPageField(outcome);
                break;
            case VirtualKey.Escape:
                e.Handled = true;
                FinishPageField(_pageFieldInput.Cancel(_firstVisiblePage));
                break;
        }
    }

    /// <summary>
    /// Shows the outcome's number, then either hands the focus to the canvas,
    /// where the arrow keys go on from the new page, or selects the number
    /// again for another try.
    /// </summary>
    private void FinishPageField(PageFieldOutcome outcome)
    {
        PageField.Text = outcome.Text;
        if (!outcome.ToCanvas)
        {
            PageField.SelectAll();
            return;
        }
        // Focusing the scroller itself brings nothing into view, so the
        // ChangeView a navigation just queued is left to land as asked.
        if (!FocusPageView()) FocusAfterPaletteFallback();
    }

    /// <summary>
    /// Hands the page view the focus. It is a tab stop only while it holds
    /// focus handed to it: a focusable scroller takes the focus on any click
    /// on its blank canvas, which would pull the keyboard out of an open
    /// retype editor (<c>Tests/CanvasFocusSmoke.cs</c>).
    /// </summary>
    private bool FocusPageView()
    {
        PageScroller.IsTabStop = true;
        if (PageScroller.Focus(FocusState.Programmatic)) return true;
        PageScroller.IsTabStop = false;
        return false;
    }

    /// <summary>The page view gave the focus away: no tab stop again until it is handed back.</summary>
    private void PageScroller_LostFocus(object sender, RoutedEventArgs e)
    {
        if (ReferenceEquals(e.OriginalSource, PageScroller)) PageScroller.IsTabStop = false;
    }

    /// <summary>
    /// The focused page view keeps the toolbar's page keys (<see cref="CanvasPageKeys"/>):
    /// the scroller would take Ctrl+Home/End/Up/Down itself before the
    /// First/Previous/Next/Last accelerators saw them. Only for the scroller
    /// itself; a text box on the page keeps its own keys.
    /// </summary>
    private void PageScroller_PreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (!ReferenceEquals(e.OriginalSource, PageScroller)
            || CanvasPageKeys.Pressed(e.Key.ToString(), HeldShortcutModifiers()) is not { } jump) return;
        e.Handled = true;
        switch (jump)
        {
            case CanvasPageKey.First: JumpToPageBoundary(last: false); break;
            case CanvasPageKey.Previous: StepPage(-1); break;
            case CanvasPageKey.Next: StepPage(1); break;
            case CanvasPageKey.Last: JumpToPageBoundary(last: true); break;
        }
    }

    /// <summary>The percentage's menu: Fit width, Fit page and the fixed sizes, through the buttons' own zoom path.</summary>
    private void BuildZoomMenu()
    {
        var menu = new MenuFlyout();
        foreach (var preset in ZoomPresets.All)
        {
            var item = new MenuFlyoutItem { Text = ZoomPresets.Label(preset), Tag = preset.Id };
            item.Click += (_, _) => ApplyZoom(preset.Zoom);
            menu.Items.Add(item);
        }
        ZoomMenuButton.Flyout = menu;
        AutomationProperties.SetName(ZoomMenuButton, I18n.T("editor-zoom-level"));
        ToolTipService.SetToolTip(ZoomMenuButton, I18n.T("editor-zoom-level"));
    }
}
