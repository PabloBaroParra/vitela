using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>The search over the comment cards (GTK #906): it hides, never removes, so nothing is redrawn per key.</summary>
public sealed partial class MainWindow
{
    private readonly TextBox _commentSearch = new();
    private readonly TextBlock _commentSearchStatus = new() { TextWrapping = TextWrapping.Wrap };
    /// <summary>Each card with what it is searched by and its page's heading.</summary>
    private readonly List<(string Haystack, FrameworkElement Card, FrameworkElement Heading)> _commentCards = [];
    private string? _commentSearchSession;

    private void BuildCommentSearch(StackPanel page)
    {
        _commentSearch.PlaceholderText = I18n.T("comments-search");
        AutomationProperties.SetName(_commentSearch, I18n.T("comments-search"));
        AutomationProperties.SetAutomationId(_commentSearch, "CommentSearch");
        AutomationProperties.SetLiveSetting(_commentSearchStatus, Microsoft.UI.Xaml.Automation.Peers.AutomationLiveSetting.Polite);
        _commentSearch.TextChanged += (_, _) => ApplyCommentSearch();
        _commentSearch.KeyDown += (_, args) =>
        {
            if (args.Key != global::Windows.System.VirtualKey.Escape || _commentSearch.Text.Length == 0) return;
            _commentSearch.Text = "";
            args.Handled = true;
        };
        page.Children.Add(_commentSearch);
        page.Children.Add(_commentSearchStatus);
    }

    /// <summary>Another document's comments are not what the reader was looking through.</summary>
    private void KeepCommentSearchFor(string? sessionId)
    {
        if (_commentSearchSession == sessionId) return;
        _commentSearchSession = sessionId;
        _commentSearch.Text = "";
    }

    private void ApplyCommentSearch()
    {
        static Visibility Shown(bool shown) => shown ? Visibility.Visible : Visibility.Collapsed;
        var query = _commentSearch.Text;
        var shown = 0;
        foreach (var page in _commentCards.GroupBy(card => card.Heading))
        {
            var onPage = 0;
            foreach (var card in page)
            {
                var matches = CommentSearch.Matches(card.Haystack, query);
                card.Card.Visibility = Shown(matches);
                if (matches) onPage++;
            }
            page.Key.Visibility = Shown(onPage > 0);
            shown += onPage;
        }
        _commentSearch.Visibility = Shown(_commentCards.Count > 0);
        _commentSearchStatus.Visibility = Shown(_commentCards.Count > 0 && !string.IsNullOrWhiteSpace(query));
        _commentSearchStatus.Text = shown == 0 ? I18n.T("comments-search-empty") : I18n.T("comments-search-count", ("shown", shown), ("count", _commentCards.Count));
    }
}
