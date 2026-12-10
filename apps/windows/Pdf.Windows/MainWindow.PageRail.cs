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
/// What a row shows is the shared cache's picture of the page it holds now
/// (<see cref="_thumbnails"/>, keyed by <see cref="_pageKeys"/>): a row whose
/// picture was dropped — a content edit, a turned page, an undo, another
/// document — renders again, keeping the old picture up until the new one
/// lands.
/// </para>
/// </remarks>
public sealed partial class MainWindow
{
    /// <summary>Shared with Organize: one byte budget, one set of moments a picture goes stale.</summary>
    private readonly ThumbnailCache<WriteableBitmap> _thumbnails = new();
    private readonly PageKeys _pageKeys = new();
    private readonly List<RailRow> _railRows = [];
    /// <summary>The rows whose image shows a thumbnail, so forgetting the far ones does not walk the whole rail.</summary>
    private readonly HashSet<int> _railPainted = [];
    private int _railCurrent = -1;
    private bool _railPassQueued;
    private bool _railPassRunning;
    private bool _railPassAgain;
    private bool _railConnected;

    private sealed class RailRow(ListViewItem item, Border frame, Image image)
    {
        public ListViewItem Item { get; } = item;
        public Border Frame { get; } = frame;
        public Image Image { get; } = image;
        public ThumbnailKey? Shown { get; set; }
        /// <summary>A render that failed for this key in this cache generation: not asked again until one of the two moves on.</summary>
        public (ThumbnailKey Key, ulong Generation)? Failed { get; set; }
    }

    /// <summary>One row per page, each sized from its page before anything renders, so a landing thumbnail moves no row.</summary>
    private List<ListViewItem> BuildRailRows()
    {
        ConnectRail();
        EnsurePageKeys();
        _railRows.Clear();
        _railPainted.Clear();
        _railCurrent = -1;
        var pages = _session?.Pages ?? [];
        var items = new List<ListViewItem>(pages.Count);
        for (var index = 0; index < pages.Count; index++)
        {
            var (width, height) = RailWindow.ThumbnailSize(pages[index].WidthPt, pages[index].HeightPt);
            var image = new Image { Stretch = Stretch.Uniform, Width = width, Height = height };
            var frame = new Border
            {
                Child = image,
                BorderThickness = new Thickness(2),
                BorderBrush = RailFrameBrush(current: false),
                // An unrendered page reads as paper, as on the canvas.
                Background = new SolidColorBrush(Microsoft.UI.Colors.White),
                HorizontalAlignment = HorizontalAlignment.Center,
            };
            var number = new TextBlock { Text = (index + 1).ToString(), HorizontalAlignment = HorizontalAlignment.Center };
            AutomationProperties.SetAccessibilityView(number, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
            var body = new StackPanel { Spacing = 4, Padding = new Thickness(0, 4, 0, 4) };
            body.Children.Add(frame);
            body.Children.Add(number);
            var item = new ListViewItem { Content = body, HorizontalContentAlignment = HorizontalAlignment.Center };
            AutomationProperties.SetName(item, I18n.T("editor-page-item", ("page", index + 1)));
            _railRows.Add(new RailRow(item, frame, image));
            items.Add(item);
        }
        ScheduleRailPass();
        return items;
    }

    private void ClearRailRows()
    {
        _railRows.Clear();
        _railPainted.Clear();
        _railCurrent = -1;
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

    /// <summary>The page the canvas shows gets the accent frame; the one before it goes back to the hairline.</summary>
    private void MarkRailCurrent(int current)
    {
        if (current == _railCurrent) return;
        if (_railCurrent >= 0 && _railCurrent < _railRows.Count) _railRows[_railCurrent].Frame.BorderBrush = RailFrameBrush(current: false);
        _railCurrent = current >= 0 && current < _railRows.Count ? current : -1;
        if (_railCurrent >= 0) _railRows[_railCurrent].Frame.BorderBrush = RailFrameBrush(current: true);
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
        foreach (var index in _railPainted.Where(index => !kept.Contains(index)).ToArray()) ForgetRailPicture(index);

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
        if (index >= _railRows.Count || !ReferenceEquals(_railRows[index], row) || _pageKeys.At(index) != key.Page) return;
        if (outcome.Bitmap is { } bitmap)
        {
            row.Image.Source = bitmap;
            row.Shown = key;
            row.Failed = null;
            _railPainted.Add(index);
        }
        else if (outcome.Error is { } error)
        {
            row.Failed = (key, generation);
            ToolTipService.SetToolTip(row.Item, error);
        }
    }

    private void ForgetRailPicture(int index)
    {
        _railPainted.Remove(index);
        if (index >= _railRows.Count) return;
        _railRows[index].Image.Source = null;
        _railRows[index].Shown = null;
    }

    private double RailScale() => _xamlRoot?.RasterizationScale ?? Content?.XamlRoot?.RasterizationScale ?? 1.0;
}
