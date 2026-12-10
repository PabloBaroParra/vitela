using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The canvas pages for the keyboard and a screen reader (GTK #739). Each
/// page slot is a group named "Page N of M" (<see cref="CanvasPages"/>), and
/// one slot at a time is the canvas's Tab stop: the page on screen, or the
/// focused page while it holds the focus. Tab therefore enters the document
/// where the user is reading and leaves it with the next press, whatever the
/// page count. Alt+Page Down / Alt+Page Up turn to the next or previous page
/// and give it the focus, keeping the horizontal scroll.
///
/// A slot takes the focus only from the keyboard or when it is handed over
/// (Enter in the page field, a page turn): <c>AllowFocusOnInteraction</c> is
/// off, so a click on a page or on the blank canvas never pulls the keyboard
/// out of an open retype editor (<c>Tests/CanvasFocusSmoke.cs</c>). And a
/// slot taking the focus never scrolls itself into view — a page taller or
/// wider than the view would otherwise jump to its top-left corner — the
/// navigation that handed it the focus has already placed the view.
/// </summary>
public sealed partial class MainWindow
{
    /// <summary>The slot that is the canvas's Tab stop, if any.</summary>
    private int? _pageTabStop;
    /// <summary>The slot holding the focus itself (not a box on it), if any.</summary>
    private int? _focusedPageSlot;
    /// <summary>
    /// The slot that took the focus and has not yet asked to be brought into
    /// view for it: that one request is declined. Cleared by the request, by
    /// the slot losing the focus, or by an explicit bring-into-view.
    /// </summary>
    private Border? _pageSlotFocusArriving;

    /// <summary>Makes a new page slot a named, keyboard-only focus target that is not yet a Tab stop.</summary>
    private void ConnectPageSlotFocus(Border container)
    {
        container.IsTabStop = false;
        container.AllowFocusOnInteraction = false;
        AutomationProperties.SetAutomationControlType(container, AutomationControlType.Group);
        container.GettingFocus += (_, args) =>
        {
            if (ReferenceEquals(args.NewFocusedElement, container)) _pageSlotFocusArriving = container;
        };
        container.BringIntoViewRequested += (_, args) =>
        {
            if (!ReferenceEquals(args.TargetElement, container) || !ReferenceEquals(_pageSlotFocusArriving, container)) return;
            _pageSlotFocusArriving = null;
            args.Handled = true;
        };
        container.GotFocus += (_, args) =>
        {
            // The flag outlives GotFocus: a focus from the Tab key asks to be
            // brought into view only after GotFocus has run.
            if (!ReferenceEquals(args.OriginalSource, container)) return;
            _focusedPageSlot = PageSlotIndex(container);
            container.BorderBrush = FocusedPageBorderBrush();
        };
        container.LostFocus += (_, args) =>
        {
            if (!ReferenceEquals(args.OriginalSource, container)) return;
            if (ReferenceEquals(_pageSlotFocusArriving, container)) _pageSlotFocusArriving = null;
            container.BorderBrush = new SolidColorBrush(Microsoft.UI.Colors.Gray);
            if (_focusedPageSlot is { } index && index < _slots.Count && ReferenceEquals(_slots[index].Container, container))
                _focusedPageSlot = null;
            MovePageTabStop();
        };
    }

    private static Brush FocusedPageBorderBrush() =>
        Application.Current.Resources.TryGetValue("AccentFillColorDefaultBrush", out var brush) && brush is Brush accent
            ? accent
            : new SolidColorBrush(Microsoft.UI.Colors.DodgerBlue);

    /// <summary>Names every slot "Page N of M" and starts the Tab stop afresh; run whenever the slots are rebuilt.</summary>
    private void NamePageSlots()
    {
        _pageTabStop = null;
        _focusedPageSlot = null;
        _pageSlotFocusArriving = null;
        for (var index = 0; index < _slots.Count; index++)
            AutomationProperties.SetName(_slots[index].Container, CanvasPages.Name(index, _slots.Count));
        MovePageTabStop();
    }

    /// <summary>The slots are gone (no document on this tab): nothing is a Tab stop.</summary>
    private void ForgetPageSlotFocus()
    {
        _pageTabStop = null;
        _focusedPageSlot = null;
        _pageSlotFocusArriving = null;
    }

    /// <summary>Puts the single Tab stop on the current page, unless a focused page keeps it.</summary>
    private void MovePageTabStop() => MovePageTabStopTo(CanvasPages.TabStop(_firstVisiblePage, _focusedPageSlot, _slots.Count));

    private void MovePageTabStopTo(int? stop)
    {
        if (stop == _pageTabStop) return;
        if (_pageTabStop is { } old && old < _slots.Count) _slots[old].Container.IsTabStop = false;
        _pageTabStop = stop;
        if (stop is { } page) _slots[page].Container.IsTabStop = true;
    }

    private int? PageSlotIndex(object? source)
    {
        if (source is not Border border) return null;
        var index = _slots.FindIndex(slot => ReferenceEquals(slot.Container, border));
        return index < 0 ? null : index;
    }

    /// <summary>
    /// Hands the current page the focus — Enter in the page field, or the
    /// command palette closing over the page view.
    /// </summary>
    private bool FocusPageView() =>
        CanvasPages.TabStop(_firstVisiblePage, focused: null, _slots.Count) is { } page
        && FocusPageSlot(page, FocusState.Programmatic);

    /// <summary>Makes page <paramref name="index"/> the Tab stop and gives it the focus.</summary>
    private bool FocusPageSlot(int index, FocusState state)
    {
        if (index < 0 || index >= _slots.Count || PageScroller.Visibility != Visibility.Visible) return false;
        MovePageTabStopTo(index);
        if (!_slots[index].Container.Focus(state))
        {
            _pageSlotFocusArriving = null;
            MovePageTabStop();
            return false;
        }
        _focusedPageSlot = index;
        return true;
    }

    /// <summary>Whether the keyboard is on the canvas itself: a page slot, or the scroller.</summary>
    private bool IsPageViewFocused() =>
        FocusManager.GetFocusedElement(PageScroller.XamlRoot) is { } focused
        && (ReferenceEquals(focused, PageScroller) || PageSlotIndex(focused) is not null);

    /// <summary>
    /// Alt+Page Down / Alt+Page Up: puts the next or previous page at the top
    /// of the view and gives it the focus, so a screen reader names it. The
    /// horizontal position is left where the user had it.
    /// </summary>
    private void TurnCanvasPage(CanvasPageKey key)
    {
        if (_session is not { PageCount: > 0 } || _isBusy || _organizing || _dialogOpen || IsPaletteOpen
            || PageScroller.Visibility != Visibility.Visible || _spans.Count == 0) return;
        var from = CanvasPages.TurnFrom(_focusedPageSlot, _firstVisiblePage, _lastVisiblePage);
        if (CanvasPages.Neighbour(key, from, _spans.Count) is not { } target) return;
        var left = PageScroller.HorizontalOffset;
        FocusPageSlot(target, FocusState.Keyboard);
        NavigateToPage(target, left);
    }

}
