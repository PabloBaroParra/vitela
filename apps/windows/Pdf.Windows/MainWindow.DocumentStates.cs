using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;

namespace Pdf.Windows;

/// <summary>Empty/error presentation and availability of document-wide commands.</summary>
public sealed partial class MainWindow
{
    private void ShowEmpty(string message)
    {
        CloseOrganizeView();
        EmptyStateMessage.Text = message;
        EmptyState.Visibility = Visibility.Visible;
        ErrorState.Visibility = Visibility.Collapsed;
        PageScroller.Visibility = Visibility.Collapsed;
        ClearPageField();
        PageNavigationList.ItemsSource = null;
        ClearRailRows();
        ZoomLevel.Text = "";
        RefreshSessionCommands();
    }

    private void ShowError(UserSafeError error)
    {
        CloseOrganizeView();
        ErrorState.Text = error.Message + " " + I18n.T("error-reference", ("id", error.CorrelationId));
        ErrorState.Visibility = Visibility.Visible;
        EmptyState.Visibility = Visibility.Collapsed;
        PageScroller.Visibility = Visibility.Collapsed;
        RefreshSessionCommands();
    }

    private void SetBusy(bool isBusy)
    {
        isBusy |= _printingDocument;
        _isBusy = isBusy;
        BusyIndicator.IsActive = isBusy;
        BusyIndicator.Visibility = isBusy ? Visibility.Visible : Visibility.Collapsed;
        OpenButton.IsEnabled = !isBusy;
        OpenSampleButton.IsEnabled = !isBusy;
        UpdateMatchButtons();
        RefreshSessionCommands();
        // Busy is a gate, not a replacement for the current permission snapshot.
        UpdateAnnotationControls(_annotationState);
        ScheduleQuickActions();
    }

    private void RefreshSessionCommands()
    {
        var hasPages = !_isBusy && _session is { PageCount: > 0 };
        ZoomInButton.IsEnabled = hasPages;
        ZoomOutButton.IsEnabled = hasPages;
        FitWidthButton.IsEnabled = hasPages;
        FitPageButton.IsEnabled = hasPages;
        ZoomMenuButton.IsEnabled = hasPages;
        // Off, not hidden, on a document that withholds /P bit 3; the
        // tooltip says why, and Ctrl+P states it on the print status line.
        // Fail-closed like ContentEditingAllowed below; with no session the
        // tooltip stays the plain one, since there is no document to refuse.
        PrintButton.IsEnabled = hasPages && _session?.PrintingAllowed == true;
        var printingRefused = _session is { PrintingAllowed: false };
        ToolTipService.SetToolTip(PrintButton, printingRefused ? I18n.T("refusal-print-forbidden") : I18n.T("editor-print-tooltip"));
        ShareButton.IsEnabled = hasPages && !_sharingDocument;
        UpdateSearchControls();
        SaveButton.IsEnabled = hasPages;
        ProtectButton.IsEnabled = !_isBusy && _session?.ContentEditingAllowed == true;
        // Core owns compression and output permission refusals, not the shell.
        CompressButton.IsEnabled = !_isBusy && _session is not null;
        ExportImagesButton.IsEnabled = hasPages;
        ExtractPagesButton.IsEnabled = hasPages;
        SplitPagesButton.IsEnabled = !_isBusy && _session is { PageCount: > 1 };
        OrganizeButton.IsEnabled = hasPages;
        UpdateMetadataControls();
        FormFieldsScroller.IsEnabled = !_isBusy && _session is not null;
        UpdatePageNavigationControls();
        // Edits, undo and saves all pass through here: the strip's unsaved markers follow.
        SyncTabStrip();
    }
}
