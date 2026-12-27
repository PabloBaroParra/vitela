using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>The comments section: one card per thread; the core owns the merged snapshot.</summary>
public sealed partial class MainWindow
{
    private readonly StackPanel _commentsList = new() { Spacing = 8 };
    private readonly TextBlock _commentsHeading = new() { FontSize = 18, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold };
    private IReadOnlyList<CommentThread>? _shownComments;

    /// <summary>A section at the foot of the Annotate page, under the document properties: a comment is an annotation.</summary>
    private void BuildCommentsPanel()
    {
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(_commentsList, "CommentsList");
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(_commentsHeading, "CommentsHeading");
        var page = _toolPages[Viewer.ShellModes.AnnotatePage];
        page.Children.Add(CommentsHeader());
        BuildCommentSearch(page);
        page.Children.Add(_commentsList);
        UpdateCommentsPanel(null);
    }

    private void UpdateCommentsPanel(AnnotationState? state)
    {
        var comments = state?.Comments ?? [];
        if (!ReferenceEquals(comments, _shownComments))
        {
            _shownComments = comments;
            _commentsHeading.Text = I18n.T("comments-title", ("count", comments.Count));
            _commentsList.Children.Clear();
            _commentButtons.Clear();
            _commentCards.Clear();
            if (comments.Count == 0)
                _commentsList.Children.Add(new TextBlock { Text = I18n.T("comments-empty"), TextWrapping = TextWrapping.Wrap });
            foreach (var page in comments.GroupBy(thread => thread.Root.PageIndex).OrderBy(group => group.Key))
            {
                var heading = new Button { HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Left, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, Tag = page.Key };
                ToolTipService.SetToolTip(heading, I18n.T("comments-page-heading-tooltip", ("page", page.Key + 1)));
                heading.Click += (_, _) => NavigateFromToolbar((int)page.Key);
                _commentButtons.Add((heading, true));
                _commentsList.Children.Add(heading);
                foreach (var thread in page)
                {
                    var card = CommentCard(state!, thread);
                    _commentsList.Children.Add(card);
                    _commentCards.Add((thread, CommentSearch.Haystack(thread), card, heading));
                }
            }
            KeepCommentSearchFor(state?.SessionId);
            PruneCommentFilters();
            ApplyCommentSearch();
        }
        // A thread's own buttons also know their thread: see CommentCard.
        var ready = _session is not null && !_isBusy && !_organizing && !_dialogOpen;
        foreach (var (button, allowed) in _commentButtons) button.IsEnabled = ready && allowed;
        UpdateDeleteShownComments();
    }

    private async Task ReadCommentAsync(Comment comment)
    {
        if (_session is null || _isBusy || _organizing || _dialogOpen || comment.PageIndex >= _slots.Count) return;
        SetAnnotationsHidden(false);
        _selectedAnnotationId = _annotationState?.SelectionFor(comment);
        UpdateAnnotationControls(_annotationState);
        RedrawAnnotations();
        var index = (int)comment.PageIndex;
        var slot = _slots[index];
        var placed = _facade.PlaceRect(comment.Rect, PlacementOf(slot, index));
        slot.Annotations.StartBringIntoView(new BringIntoViewOptions
        {
            TargetRect = new global::Windows.Foundation.Rect(placed.Left, placed.Top, Math.Max(1, placed.Width), Math.Max(1, placed.Height)),
            AnimationDesired = false,
        });
        await ShowModalAsync(new ContentDialog
        {
            XamlRoot = PageScroller.XamlRoot,
            Title = I18n.T("comments-read-title", ("page", comment.PageIndex + 1)),
            Content = new TextBox { Header = CommentByline(comment),
                IsReadOnly = true, AcceptsReturn = true, Text = comment.Contents, TextWrapping = TextWrapping.Wrap, MinWidth = 300, MinHeight = 120, MaxHeight = 300 },
            CloseButtonText = I18n.T("comments-close"),
            DefaultButton = ContentDialogButton.Close,
        });
    }
}
