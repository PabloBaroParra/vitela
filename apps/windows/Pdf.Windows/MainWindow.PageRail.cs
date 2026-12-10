using System.Collections.ObjectModel;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The page rail's thumbnails (GTK #736 <c>document/rail.rs</c>): each row a
/// page-shaped thumbnail over its number, the current page framed in the
/// accent.
/// </summary>
/// <remarks>
/// <para>
/// A document can run to thousands of pages, so the rail never renders all of
/// them. A pass reads which rows the list has on screen and renders those and
/// a few either side (<see cref="RailWindow"/>), nearest first and one at a
/// time, in the facade's thumbnail lane — and only once the canvas has the
/// pages it is showing, so the rail never delays the page the reader is
/// waiting on. Rows far from the viewport go back to their placeholder. A
/// rail that is not on screen — folded away, or the editor not on show —
/// renders nothing.
/// </para>
/// <para>
/// A row is its page — matched by the core's PageId — so a page edit keeps
/// every row it did not touch, picture and all. What a row shows is the
/// shared cache's picture of its page at its turn (<see cref="_thumbnails"/>):
/// a row whose picture was dropped — a content edit, a turned page, another
/// document — renders again, keeping the old picture up until the new one
/// lands.
/// </para>
/// </remarks>
public sealed partial class MainWindow
{
    /// <summary>Shared with Organize: one byte budget, one set of moments a picture goes stale.</summary>
    private readonly ThumbnailCache<WriteableBitmap> _thumbnails = new();
    /// <summary>What the list shows: one item per row, in page order.</summary>
    private readonly ObservableCollection<ListViewItem> _railItems = [];
    private readonly List<RailRow> _railRows = [];
    /// <summary>Every row by its page's PageId, so a page edit moves the rows it touched and keeps the rest.</summary>
    private readonly Dictionary<uint, RailRow> _railRowsById = [];
    /// <summary>The rows whose image shows a thumbnail, so forgetting the far ones does not walk the whole rail.</summary>
    private readonly HashSet<RailRow> _railPainted = [];
    private RailRow? _railCurrent;
    private bool _railPassQueued;
    private bool _railPassRunning;
    private bool _railPassAgain;
    private bool _railConnected;
    /// <summary>How long the last <see cref="SyncRailRows"/> took, for the opt-in smoke's timings.</summary>
    private long _railSyncTicks;

    private sealed class RailRow(uint page, ListViewItem item, Border frame, Image image, TextBlock number)
    {
        public uint Page { get; } = page;
        public ListViewItem Item { get; } = item;
        public Border Frame { get; } = frame;
        public Image Image { get; } = image;
        public TextBlock Number { get; } = number;
        /// <summary>The row's position as of the last <see cref="SyncRailRows"/>; -1 before it has one.</summary>
        public int Index { get; set; } = -1;
        public ThumbnailKey? Shown { get; set; }
        /// <summary>A render that failed for this key in this cache generation: not asked again until one of the two moves on.</summary>
        public (ThumbnailKey Key, ulong Generation)? Failed { get; set; }
    }

    /// <summary>
    /// Brings the rows in line with the session's pages: rows are matched by
    /// PageId, so a page edit takes out and puts back only the rows it moved
    /// (<see cref="RailRowOrder"/>), builds rows only for new pages, and
    /// renumbers or reshapes in place the rest. Each new row is sized from
    /// its page before anything renders, so a landing thumbnail moves no row.
    /// </summary>
    private void SyncRailRows()
    {
        var clock = System.Diagnostics.Stopwatch.StartNew();
        ConnectRail();
        if (!ReferenceEquals(PageNavigationList.ItemsSource, _railItems)) PageNavigationList.ItemsSource = _railItems;
        var ids = _session?.PageIds ?? [];
        var pages = _session?.Pages ?? [];
        var edits = RailRowOrder.Plan([.. _railRows.Select(row => row.Page)], ids);
        // Taking the selected row out makes the list pick and lay out a
        // replacement selection first; SyncPageNavigation selects the current
        // page again once the rows are in place.
        if (edits.Count > 0) PageNavigationList.SelectedIndex = -1;
        foreach (var edit in edits)
        {
            if (edit.Insert)
            {
                if (!_railRowsById.TryGetValue(edit.Page, out var row)) _railRowsById[edit.Page] = row = CreateRailRow(edit.Page);
                _railRows.Insert(edit.Index, row);
                _railItems.Insert(edit.Index, row.Item);
            }
            else
            {
                _railRows.RemoveAt(edit.Index);
                _railItems.RemoveAt(edit.Index);
            }
        }
        if (_railRowsById.Count != _railRows.Count)
        {
            var kept = ids.ToHashSet();
            foreach (var gone in _railRowsById.Keys.Where(id => !kept.Contains(id)).ToArray()) _railRowsById.Remove(gone);
            _railPainted.RemoveWhere(row => !kept.Contains(row.Page));
        }
        for (var index = 0; index < _railRows.Count && index < pages.Count; index++) PlaceRailRow(_railRows[index], index, pages[index]);
        MarkRailCurrent(-1);
        _railSyncTicks = clock.ElapsedTicks;
        ScheduleRailPass();
    }

    private RailRow CreateRailRow(uint page)
    {
        var image = new Image { Stretch = Stretch.Uniform };
        var frame = new Border
        {
            Child = image,
            BorderThickness = new Thickness(2),
            BorderBrush = RailFrameBrush(current: false),
            // An unrendered page reads as paper, as on the canvas.
            Background = new SolidColorBrush(Microsoft.UI.Colors.White),
            HorizontalAlignment = HorizontalAlignment.Center,
        };
        var number = new TextBlock { HorizontalAlignment = HorizontalAlignment.Center };
        AutomationProperties.SetAccessibilityView(number, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        var body = new StackPanel { Spacing = 4, Padding = new Thickness(0, 4, 0, 4) };
        body.Children.Add(frame);
        body.Children.Add(number);
        var item = new ListViewItem { Content = body, HorizontalContentAlignment = HorizontalAlignment.Center };
        return new RailRow(page, item, frame, image, number);
    }

    /// <summary>Gives a row its position's number and name and its page's shape, touching only what changed.</summary>
    private static void PlaceRailRow(RailRow row, int index, Facade.PageDimensions page)
    {
        if (row.Index != index)
        {
            row.Index = index;
            row.Number.Text = (index + 1).ToString();
            AutomationProperties.SetName(row.Item, I18n.T("editor-page-item", ("page", index + 1)));
        }
        var (width, height) = RailWindow.ThumbnailSize(page.WidthPt, page.HeightPt);
        // A turned page: the box takes its new shape, the old picture stays
        // up until the turned one lands.
        if (row.Image.Width != width || row.Image.Height != height)
        {
            row.Image.Width = width;
            row.Image.Height = height;
        }
    }

    /// <summary>Another document, or none: its rows mean nothing to the next one, whose PageIds start over.</summary>
    private void ClearRailRows()
    {
        _railRows.Clear();
        _railItems.Clear();
        _railRowsById.Clear();
        _railPainted.Clear();
        _railCurrent = null;
    }

    /// <summary>Hooks the rail's own scrolling and its column folding, once its template exists.</summary>
    private void ConnectRail()
    {
        if (_railConnected) return;
        _railConnected = true;
        PageNavigationList.SizeChanged += (_, _) => ScheduleRailPass();
        PagesSidebar.RegisterPropertyChangedCallback(UIElement.VisibilityProperty, (_, _) => ScheduleRailPass());
        PageNavigationList.Loaded += (_, _) => ConnectRailScroller();
        ConnectRailScroller();
    }

    private bool _railScrollerConnected;

    private void ConnectRailScroller()
    {
        if (_railScrollerConnected || FindDescendant<ScrollViewer>(PageNavigationList) is not { } scroller) return;
        _railScrollerConnected = true;
        scroller.ViewChanged += (_, _) => ScheduleRailPass();
    }

    private static T? FindDescendant<T>(DependencyObject root) where T : DependencyObject
    {
        for (var index = 0; index < VisualTreeHelper.GetChildrenCount(root); index++)
        {
            var child = VisualTreeHelper.GetChild(root, index);
            if (child is T found) return found;
            if (FindDescendant<T>(child) is { } deeper) return deeper;
        }
        return null;
    }

    /// <summary>The page the canvas shows gets the accent frame; the one before it goes back to the hairline. -1 frames none.</summary>
    private void MarkRailCurrent(int current)
    {
        var row = current >= 0 && current < _railRows.Count ? _railRows[current] : null;
        if (ReferenceEquals(row, _railCurrent)) return;
        if (_railCurrent is not null) _railCurrent.Frame.BorderBrush = RailFrameBrush(current: false);
        _railCurrent = row;
        if (row is not null) row.Frame.BorderBrush = RailFrameBrush(current: true);
    }

    private static Brush RailFrameBrush(bool current) => current
        ? FocusedPageBorderBrush()
        : Application.Current.Resources.TryGetValue("VitelaHairlineBrush", out var brush) && brush is Brush hairline
            ? hairline
            : new SolidColorBrush(Microsoft.UI.Colors.LightGray);

    private bool RailOnScreen => _session is not null && !_organizing && _railRows.Count > 0
        && PagesSidebar.Visibility == Visibility.Visible && EditorView.Visibility == Visibility.Visible
        && PageNavigationList.ActualHeight > 0;

    /// <summary>The rows the list has on screen; null before its first layout.</summary>
    private PageWindow? RailVisibleRows() =>
        PageNavigationList.ItemsPanelRoot is ItemsStackPanel { FirstVisibleIndex: >= 0 } panel && panel.LastVisibleIndex >= panel.FirstVisibleIndex
            ? new PageWindow(panel.FirstVisibleIndex, panel.LastVisibleIndex)
            : null;

    /// <summary>Runs a pass at low priority, after whatever asked for it has laid out. Coalesces: one queued pass at a time.</summary>
    private void ScheduleRailPass()
    {
        if (_railPassRunning) _railPassAgain = true;
        if (_railPassQueued || _windowClosed) return;
        _railPassQueued = true;
        DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, async () =>
        {
            _railPassQueued = false;
            await RunRailPassAsync();
        });
    }

    private async Task RunRailPassAsync()
    {
        if (_railPassRunning || !RailOnScreen || _session is not { } session) return;
        var count = _railRows.Count;
        var visible = RailVisibleRows();
        var kept = RailWindow.Kept(count, visible);
        foreach (var row in _railPainted.Where(row => !kept.Contains(row.Index)).ToArray()) ForgetRailPicture(row);

        _railPassRunning = true;
        _railPassAgain = false;
        try
        {
            foreach (var index in RailWindow.Wanted(count, visible))
            {
                // A scroll, a layout or an edit since this pass began: the next
                // pass knows better which rows are wanted.
                if (_railPassAgain || !RailReady(session, count)) break;
                await ShowRailThumbnailAsync(session.SessionId, index);
            }
        }
        finally
        {
            _railPassRunning = false;
            if (_railPassAgain && !_windowClosed) ScheduleRailPass();
        }
    }

    /// <summary>
    /// Whether the pass may render: the same document and rail, no edit in
    /// flight, and the canvas holding every page it shows — rendered here,
    /// a thumbnail would stand in the core's queue in front of one.
    /// </summary>
    private bool RailReady(Facade.DocumentSession session, int count) =>
        _session?.SessionId == session.SessionId && _railRows.Count == count && RailOnScreen
        && !_isBusy && !_organizeBusy
        && !VisiblePageWindow().HasOutstandingRender(index => index < _slots.Count && _slots[index].Render.OwesRender);

    private async Task ShowRailThumbnailAsync(string sessionId, int index)
    {
        if (index >= _railRows.Count || _session is not { } session || index >= session.Pages.Count) return;
        var row = _railRows[index];
        if (ThumbnailKeyAt(index, RailWindow.ThumbnailDpi(session.Pages[index].WidthPt, RailWindow.ThumbnailWidth * RailScale())) is not { } key) return;
        // Still the cache's picture: nothing to do. Gone from the cache (an
        // edit dropped it, or the budget did): render again, the old picture
        // staying up until the new one lands.
        if (row.Shown == key && _thumbnails.TryGet(key, out _)) return;
        if (row.Failed is { } failed && failed.Key == key && _thumbnails.IsCurrent(failed.Generation)) return;

        var generation = _thumbnails.Generation;
        var outcome = await ThumbnailAsync(sessionId, index, key);
        if (index >= _railRows.Count || !ReferenceEquals(_railRows[index], row)) return;
        if (outcome.Bitmap is { } bitmap)
        {
            row.Image.Source = bitmap;
            row.Shown = key;
            row.Failed = null;
            _railPainted.Add(row);
        }
        else if (outcome.Error is { } error)
        {
            row.Failed = (key, generation);
            ToolTipService.SetToolTip(row.Item, error);
        }
    }

    private void ForgetRailPicture(RailRow row)
    {
        _railPainted.Remove(row);
        row.Image.Source = null;
        row.Shown = null;
    }

    private double RailScale() => _xamlRoot?.RasterizationScale ?? Content?.XamlRoot?.RasterizationScale ?? 1.0;
}
