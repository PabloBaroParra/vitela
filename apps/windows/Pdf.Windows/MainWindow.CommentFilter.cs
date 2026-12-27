using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>The filter beside the comment search (GTK #908): it only hides cards, as the search does.</summary>
public sealed partial class MainWindow
{
    private readonly HashSet<CommentFacet> _commentFilters = [];
    private readonly StackPanel _commentFilterChoices = new() { Spacing = 4 };
    private readonly DropDownButton _commentFilterButton = new();
    private readonly Button _clearCommentFilters = new();

    private void BuildCommentFilter()
    {
        var flyout = new Flyout { Content = new ScrollViewer { Content = _commentFilterChoices, MaxHeight = 400 } };
        flyout.Opening += (_, _) => ShowCommentFilterChoices();
        _commentFilterButton.Flyout = flyout;
        AutomationProperties.SetAutomationId(_commentFilterButton, "CommentFilter");
        ToolTipService.SetToolTip(_commentFilterButton, I18n.T("comments-filter-tooltip"));
        _clearCommentFilters.Content = I18n.T("comments-filter-clear");
        _clearCommentFilters.Click += (_, _) => { _commentFilters.Clear(); ApplyCommentSearch(); };
    }

    /// <summary>A check box for each value the cards hold now; the list stays open to pick several.</summary>
    private void ShowCommentFilterChoices()
    {
        _commentFilterChoices.Children.Clear();
        foreach (var group in CommentFilter.Offered(_commentCards.Select(card => card.Thread)).GroupBy(facet => facet.Group))
        {
            _commentFilterChoices.Children.Add(new TextBlock
            {
                Text = I18n.T(group.Key switch
                {
                    CommentFacetGroup.Author => "comments-filter-author",
                    CommentFacetGroup.Page => "comments-filter-page",
                    CommentFacetGroup.Color => "comments-filter-color",
                    _ => "comments-filter-type",
                }),
                FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
            });
            foreach (var facet in group)
            {
                var label = FacetLabel(facet);
                object content = label;
                if (facet.Value is AnnotationColor color)
                {
                    var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                    row.Children.Add(ColorChip(color));
                    row.Children.Add(new TextBlock { Text = label, VerticalAlignment = VerticalAlignment.Center });
                    content = row;
                }
                var box = new CheckBox { Content = content, IsChecked = _commentFilters.Contains(facet), Tag = facet };
                AutomationProperties.SetName(box, label);
                box.Checked += (_, _) => { _commentFilters.Add(facet); ApplyCommentSearch(); };
                box.Unchecked += (_, _) => { _commentFilters.Remove(facet); ApplyCommentSearch(); };
                _commentFilterChoices.Children.Add(box);
            }
        }
    }

    private static string FacetLabel(CommentFacet facet) => facet.Value switch
    {
        string author => author,
        uint page => I18n.T("comments-filter-page-number", ("page", page + 1)),
        AnnotationColor color => ColorName(color),
        CommentKind kind => I18n.T(CommentFilter.LabelKey(kind)),
        _ => I18n.T("comments-filter-no-author"),
    };

    /// <summary>A value no card holds any more is unpicked, so the filter never waits on what cannot match.</summary>
    private void PruneCommentFilters()
    {
        _commentFilters.IntersectWith(CommentFilter.Offered(_commentCards.Select(card => card.Thread)));
        // An open list would keep offering what is gone.
        if (_commentFilterButton.Flyout.IsOpen) ShowCommentFilterChoices();
    }

    private void ShowCommentFilterState()
    {
        var picked = _commentFilters.Count;
        _commentFilterButton.Content = picked == 0 ? I18n.T("comments-filter") : I18n.T("comments-filter-active", ("count", picked));
        AutomationProperties.SetName(_commentFilterButton, picked == 0 ? I18n.T("comments-filter-tooltip") : I18n.T("comments-filter-active-label", ("count", picked)));
        _clearCommentFilters.Visibility = picked == 0 ? Visibility.Collapsed : Visibility.Visible;
    }
}
