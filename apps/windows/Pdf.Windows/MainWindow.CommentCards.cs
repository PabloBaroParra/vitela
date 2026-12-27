using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// One comment's card (GTK #877 to #883): its text, who wrote it and when,
/// its replies, and whether the thread is resolved or locked.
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
        if (thread.Root.AnnotationId is null) card.Children.Add(Note(I18n.T("comments-read-only")));
        return card;
    }
}
