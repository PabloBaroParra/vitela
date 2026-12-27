using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>Deleting comments: one thread from its card, or every one the search and filter show (GTK #910).</summary>
public sealed partial class MainWindow
{
    private readonly Button _deleteShownComments = new();

    /// <summary>The comments' heading, with the export menu and the button that deletes the shown ones at its end.</summary>
    private Grid CommentsHeader()
    {
        var header = new Grid { ColumnSpacing = 4 };
        header.ColumnDefinitions.Add(new());
        header.ColumnDefinitions.Add(new() { Width = GridLength.Auto });
        header.ColumnDefinitions.Add(new() { Width = GridLength.Auto });
        var export = BuildCommentExport();
        Grid.SetColumn(export, 1);
        header.Children.Add(export);
        Grid.SetColumn(_deleteShownComments, 2);
        header.Children.Add(_commentsHeading);
        header.Children.Add(_deleteShownComments);
        ToolbarIcon(_deleteShownComments, ShellIcon.Delete, I18n.T("comments-bulk-delete-all"));
        AutomationProperties.SetAutomationId(_deleteShownComments, "DeleteShownComments");
        _deleteShownComments.Click += async (_, _) => await DeleteShownCommentsAsync();
        return header;
    }

    private CommentRemoval ShownCommentRemoval() =>
        CommentRemoval.Of(_commentCards.Where(card => card.Card.Visibility == Visibility.Visible).Select(card => card.Thread));

    private void UpdateDeleteShownComments()
    {
        var shown = _commentCards.Count(card => card.Card.Visibility == Visibility.Visible);
        var name = I18n.T(shown < _commentCards.Count ? "comments-bulk-delete-shown" : "comments-bulk-delete-all");
        AutomationProperties.SetName(_deleteShownComments, name);
        ToolTipService.SetToolTip(_deleteShownComments, name);
        _deleteShownComments.Visibility = _commentCards.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        // Pressing it says why when every shown comment has to stay.
        _deleteShownComments.IsEnabled = shown > 0 && _session is { } session && CommentsReady(session.SessionId);
        UpdateCommentExport();
    }

    private async Task DeleteShownCommentsAsync()
    {
        if (_session?.SessionId is not { } sessionId || !CommentsReady(sessionId)) return;
        var asked = ShownCommentRemoval();
        if (asked.Goes.Count == 0)
        {
            AnnotationStatus.Text = WithKept(I18n.T("comments-bulk-none"), asked);
            return;
        }
        var detail = I18n.T("comments-bulk-confirm-detail");
        if (asked.Kept > 0) detail += "\n" + I18n.T("comments-bulk-confirm-kept", ("count", asked.Kept));
        var answer = await ShowModalAsync(new ContentDialog
        {
            XamlRoot = PageScroller.XamlRoot,
            Title = I18n.T("comments-bulk-confirm", ("count", asked.Goes.Count)),
            Content = new TextBlock { Text = detail, TextWrapping = TextWrapping.Wrap },
            PrimaryButtonText = I18n.T("comments-bulk-delete"),
            CloseButtonText = I18n.T("comments-cancel"),
            DefaultButton = ContentDialogButton.Close,
        });
        RestoreAnnotationControls();
        if (answer != ContentDialogResult.Primary) return;
        // Only what was asked about, as it stands now: an edit may have landed meanwhile.
        var ids = asked.Goes.Select(thread => thread.Root.AnnotationId).ToHashSet();
        var now = CommentRemoval.Of(_commentCards.Select(card => card.Thread).Where(thread => ids.Contains(thread.Root.AnnotationId)));
        if (now.Goes.Count == 0) return;
        await RemoveCommentsAsync(sessionId, now.Goes, new PdfCoreEdit.RemoveComments([.. now.Goes.Select(thread => thread.Root.AnnotationId!.Value)]),
            WithKept(I18n.T("comments-bulk-did-delete", ("count", now.Goes.Count)), asked with { Locked = asked.Locked + now.Locked }));
    }

    private static string WithKept(string text, CommentRemoval removal)
    {
        if (removal.Locked > 0) text += " " + I18n.T("comments-bulk-kept-locked", ("count", removal.Locked));
        if (removal.Certified > 0) text += " " + I18n.T("comments-bulk-kept-certified", ("count", removal.Certified));
        if (removal.ReadOnly > 0) text += " " + I18n.T("comments-bulk-kept-read-only", ("count", removal.ReadOnly));
        return text;
    }

    /// <summary>Runs <paramref name="edit"/>, which deletes <paramref name="threads"/>, and says <paramref name="done"/>.</summary>
    private async Task RemoveCommentsAsync(string sessionId, IReadOnlyList<CommentThread> threads, PdfCoreEdit edit, string done)
    {
        if (!CommentsReady(sessionId)) return;
        // The canvas draws the session's own annotations; one it does not
        // list came with the file, and the page's own picture shows it.
        var drawnByPage = threads.Where(thread => _annotationState!.SelectionFor(thread.Root) is null).Select(thread => thread.Root.PageIndex).ToHashSet();
        SetBusy(true);
        try
        {
            if (drawnByPage.Count > 0)
            {
                var result = await _facade.RemoveFileCommentsAsync(sessionId, edit);
                if (_session?.SessionId != sessionId) return;
                if (!result.IsSuccess) { AnnotationStatus.Text = result.Error!.Message; return; }
                _annotationState = result.Value!;
                _filledFieldPages.UnionWith(drawnByPage);
                foreach (var page in drawnByPage) InvalidatePageRender(page);
            }
            else if (!await ApplyEditAsync(edit)) return;
            if (threads.Any(thread => thread.Root.AnnotationId == _selectedAnnotationId)) _selectedAnnotationId = null;
            RedrawAnnotations();
            AnnotationStatus.Text = done;
        }
        finally
        {
            SetBusy(false);
            RestoreAnnotationControls();
        }
    }
}
