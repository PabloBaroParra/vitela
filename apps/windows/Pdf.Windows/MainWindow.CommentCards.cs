using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// One comment's card (GTK #877 to #883): its text, who wrote it and when,
/// its replies, and what can be done to the thread. Each action is one undo
/// step the core builds, and refuses if the thread is locked or gone.
/// </summary>
public sealed partial class MainWindow
{
    /// <summary>The cards' buttons, each with whether its thread allows it.</summary>
    private readonly List<(Control Button, bool Allowed)> _commentButtons = [];

    private static string CommentByline(Comment comment) =>
        string.Join(" · ", new[] { comment.Author, CommentDate.Words(comment.Date, DateTimeOffset.Now, TimeZoneInfo.Local) }.Where(value => !string.IsNullOrEmpty(value)));

    private StackPanel CommentCard(AnnotationState state, CommentThread thread)
    {
        static StackPanel Lines(Comment comment, int maxLines)
        {
            var lines = new StackPanel { Spacing = 4 };
            lines.Children.Add(new TextBlock { Text = comment.Contents, TextWrapping = TextWrapping.Wrap, MaxLines = maxLines });
            if (CommentByline(comment) is { Length: > 0 } byline) lines.Children.Add(Note(byline));
            return lines;
        }
        static TextBlock Note(string text) => new() { Text = text, FontSize = 12, Opacity = 0.75, TextWrapping = TextWrapping.Wrap };

        var card = new StackPanel { Spacing = 4, Tag = thread };
        var read = new Button { Content = Lines(thread.Root, 3), HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch };
        read.Click += async (_, _) => { if (_session?.SessionId == state.SessionId) await ReadCommentAsync(thread.Root); };
        _commentButtons.Add((read, true));
        card.Children.Add(read);
        if (thread.Resolved) card.Children.Add(Note(I18n.T("comments-resolved")));
        if (thread.Locked) card.Children.Add(Note(I18n.T("comments-locked")));
        foreach (var reply in thread.Replies)
        {
            var lines = Lines(reply, 0);
            lines.Margin = new Thickness(16, 0, 0, 0);
            card.Children.Add(lines);
        }
        if (thread.Root.AnnotationId is not { } id)
        {
            card.Children.Add(Note(I18n.T("comments-read-only")));
            return card;
        }

        var open = state.EditingAllowed && !thread.Locked;
        var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        void Action(string label, Func<Task> run)
        {
            var button = new Button { Content = I18n.T(label) };
            button.Click += async (_, _) => await run();
            _commentButtons.Add((button, open));
            actions.Children.Add(button);
        }
        Action(thread.Resolved ? "comments-reopen" : "comments-resolve", () =>
            EditCommentAsync(state.SessionId, new PdfCoreEdit.SetCommentResolved(id, !thread.Resolved), thread.Resolved ? "comments-did-reopen" : "comments-did-resolve"));
        Action("comments-reply", () => ReplyToCommentAsync(state.SessionId, thread.Root, id));

        var menu = new MenuFlyout();
        void Entry(string label, bool enabled, Func<Task> run)
        {
            var item = new MenuFlyoutItem { Text = I18n.T(label), IsEnabled = enabled };
            item.Click += async (_, _) => await run();
            menu.Items.Add(item);
        }
        Entry("comments-edit", open && thread.TextEditable, () => RetypeCommentAsync(state.SessionId, thread.Root, id));
        Entry("comments-copy", true, () => { CopyCommentText(thread.Root.Contents); return Task.CompletedTask; });
        Entry(thread.Locked ? "comments-unlock" : "comments-lock", state.EditingAllowed, () =>
            EditCommentAsync(state.SessionId, new PdfCoreEdit.SetCommentLocked(id, !thread.Locked), thread.Locked ? "comments-did-unlock" : "comments-did-lock"));
        Entry("comments-delete-thread", open, () => DeleteCommentThreadAsync(state.SessionId, thread.Root, id));
        var more = new DropDownButton { Content = "⋯", Flyout = menu };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(more, I18n.T("comments-more"));
        ToolTipService.SetToolTip(more, I18n.T("comments-more"));
        _commentButtons.Add((more, true));
        actions.Children.Add(more);
        card.Children.Add(actions);
        return card;
    }

    /// <summary>Runs <paramref name="edit"/> unless the window moved on since the card was drawn.</summary>
    private async Task EditCommentAsync(string sessionId, PdfCoreEdit edit, string done)
    {
        if (!CommentsReady(sessionId)) return;
        SetBusy(true);
        try
        {
            if (await ApplyEditAsync(edit)) AnnotationStatus.Text = I18n.T(done);
        }
        finally
        {
            SetBusy(false);
            RestoreAnnotationControls();
        }
    }

    private bool CommentsReady(string sessionId) =>
        _session?.SessionId == sessionId && !_isBusy && !_organizing && !_dialogOpen && _annotationState?.EditingAllowed == true;

    private async Task ReplyToCommentAsync(string sessionId, Comment root, ulong id)
    {
        if (await AskCommentTextAsync(sessionId, "comments-reply", root, "") is { } text)
            await EditCommentAsync(sessionId, new PdfCoreEdit.AddCommentReply(id, text), "comments-did-reply");
    }

    private async Task RetypeCommentAsync(string sessionId, Comment root, ulong id)
    {
        if (await AskCommentTextAsync(sessionId, "comments-save", root, root.Contents) is { } text && text != root.Contents)
            await EditCommentAsync(sessionId, new PdfCoreEdit.SetCommentText(id, text), "comments-did-edit");
    }

    /// <summary>Asks for a comment's text; null when canceled. Blank text cannot be confirmed.</summary>
    private async Task<string?> AskCommentTextAsync(string sessionId, string confirm, Comment root, string text)
    {
        if (!CommentsReady(sessionId)) return null;
        var box = new TextBox
        {
            AcceptsReturn = true,
            Text = text,
            TextWrapping = TextWrapping.Wrap,
            MinWidth = 300,
            MinHeight = 120,
            MaxHeight = 300,
        };
        var title = I18n.T("comments-read-title", ("page", root.PageIndex + 1));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(box, title);
        // A TextBox writes its own line ends: opened and confirmed as it was,
        // the text must count as unchanged.
        var untouched = box.Text;
        var dialog = new ContentDialog
        {
            XamlRoot = PageScroller.XamlRoot,
            Title = title,
            Content = box,
            PrimaryButtonText = I18n.T(confirm),
            CloseButtonText = I18n.T("comments-cancel"),
            DefaultButton = ContentDialogButton.Close,
            IsPrimaryButtonEnabled = !string.IsNullOrWhiteSpace(text),
        };
        box.TextChanged += (_, _) => dialog.IsPrimaryButtonEnabled = !string.IsNullOrWhiteSpace(box.Text);
        dialog.Opened += (_, _) => box.Focus(FocusState.Programmatic);
        var answer = await ShowModalAsync(dialog);
        // An edit that landed meanwhile left the cards off, as behind any dialog.
        RestoreAnnotationControls();
        if (answer != ContentDialogResult.Primary || string.IsNullOrWhiteSpace(box.Text)) return null;
        return box.Text == untouched ? text : box.Text;
    }

    private async Task DeleteCommentThreadAsync(string sessionId, Comment root, ulong id)
    {
        if (!CommentsReady(sessionId)) return;
        // The canvas draws the session's own annotations; one it does not
        // list came with the file, and the page's own picture shows it.
        var drawnByPage = _annotationState!.SelectionFor(root) is null;
        SetBusy(true);
        try
        {
            if (drawnByPage)
            {
                var result = await _facade.RemoveFileCommentAsync(sessionId, id, root.PageIndex);
                if (_session?.SessionId != sessionId) return;
                if (!result.IsSuccess) { AnnotationStatus.Text = result.Error!.Message; return; }
                _annotationState = result.Value!;
                _filledFieldPages.Add(root.PageIndex);
                InvalidatePageRender(root.PageIndex);
            }
            else if (!await ApplyEditAsync(new PdfCoreEdit.Remove(id))) return;
            if (_selectedAnnotationId == id) _selectedAnnotationId = null;
            RedrawAnnotations();
            AnnotationStatus.Text = I18n.T("comments-did-delete");
        }
        finally
        {
            SetBusy(false);
            RestoreAnnotationControls();
        }
    }

    private void CopyCommentText(string text)
    {
        // A document that withholds copying withholds its comments too.
        if (CanSelectDocumentText()) CopyText(text, "comments-did-copy", "comments-copy-failed");
    }
}
