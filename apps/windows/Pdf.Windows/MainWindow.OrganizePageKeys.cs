using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;
using Windows.System;
using Windows.UI.Core;

namespace Pdf.Windows;

/// <summary>
/// Moving an Organize page card one place without dragging it (GTK #738):
/// the card's "Move page earlier/later" entries and Alt+Left / Alt+Right on
/// the focused card run the same move — one core move, so one undo step —
/// and the keyboard focus follows the moved card, so a second press keeps
/// moving the same page.
/// </summary>
public sealed partial class MainWindow
{
    /// <summary>
    /// Preview rather than KeyDown: the grid's own arrow navigation would
    /// otherwise take Left and Right before the card sees them.
    /// </summary>
    private async void OrganizeGrid_PreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
        if (OrganizePageSteps.Pressed(args.Key.ToString(), HeldShortcutModifiers()) is not { } step) return;
        if (OrganizeCardAround(args.OriginalSource as DependencyObject) is not { } card) return;
        // Taken even where the page cannot move, so the key never falls
        // through to the grid's own navigation at the ends of the list.
        args.Handled = true;
        await StepOrganizePageAsync(card, step);
    }

    /// <summary>Moves the page <paramref name="card"/> shows one <paramref name="step"/>; nothing at either end.</summary>
    private async Task StepOrganizePageAsync(Border card, PageStep step)
    {
        if (!OrganizePagesReady) return;
        if (OrganizePageSteps.Destination(step, _organizeCards.IndexOf(card), _organizeCards.Count) is not { } to) return;
        await EditPageAtCardAsync(card, DocumentBlockAction.Move, to);
        FocusOrganizeCard(card);
    }

    /// <summary>
    /// Gives the keyboard focus back to <paramref name="card"/>'s grid item,
    /// wherever the move put it — and away from wherever a closing menu or
    /// the busy grid left it. A refused move rebuilt the cards, so the old
    /// card is gone and nothing is focused.
    /// </summary>
    private void FocusOrganizeCard(Border card)
    {
        if (!_organizing || _showingOrganizeDocuments || !_organizeCards.Contains(card)) return;
        OrganizeGrid.UpdateLayout();
        if (OrganizeGrid.ContainerFromItem(card) is Control item) item.Focus(FocusState.Keyboard);
    }

    /// <summary>The page card <paramref name="source"/> is, or sits inside: its grid item, a button on it.</summary>
    private Border? OrganizeCardAround(DependencyObject? source)
    {
        for (var node = source; node is not null && node != OrganizeGrid; node = VisualTreeHelper.GetParent(node))
        {
            if (node is Border border && _organizeCards.Contains(border)) return border;
            if (node is GridViewItem { Content: Border content } && _organizeCards.Contains(content)) return content;
        }
        return null;
    }

    /// <summary>The modifier keys held right now, as <see cref="ShellShortcut"/> names them.</summary>
    private static ShortcutModifiers HeldShortcutModifiers()
    {
        static bool Down(VirtualKey key) => InputKeyboardSource.GetKeyStateForCurrentThread(key).HasFlag(CoreVirtualKeyStates.Down);
        var held = ShortcutModifiers.None;
        if (Down(VirtualKey.Control)) held |= ShortcutModifiers.Control;
        if (Down(VirtualKey.Menu)) held |= ShortcutModifiers.Menu;
        if (Down(VirtualKey.Shift)) held |= ShortcutModifiers.Shift;
        if (Down(VirtualKey.LeftWindows) || Down(VirtualKey.RightWindows)) held |= ShortcutModifiers.Windows;
        return held;
    }
}
