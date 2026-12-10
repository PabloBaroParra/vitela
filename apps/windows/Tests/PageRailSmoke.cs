using System.Diagnostics;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// Opt-in harness for the page rail's thumbnails (GTK #736): the rows on
/// screen get a page-shaped thumbnail, each row keeps its "Page N" name, the
/// accent frame follows the page the canvas shows, a turned page's thumbnail
/// is rendered again and an undo brings the upright one back, and a folded
/// rail renders nothing. No native input: it drives the window's own
/// navigation, page turn and undo. Set VITELA_SMOKE_OUTPUT to an existing
/// directory for its log.
/// </summary>
public partial class App : Application
{
    private MainWindow? _window;
    public App() => BundledPdfium.PointCoreAtBundledLibrary();
    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var output = Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")
            ?? throw new InvalidOperationException("Set VITELA_SMOKE_OUTPUT to an existing directory.");
        var log = Path.Combine(output, "page-rail-smoke.log");
        File.WriteAllText(log, "");
        UnhandledException += (_, error) => File.AppendAllText(log, "\nUNHANDLED " + error.Exception);
        _window = new MainWindow();
        _window.Activate();
        try
        {
            var report = await _window.PageRailSmokeAsync();
            File.AppendAllText(log, "PASS the visible rail rows show page-shaped thumbnails named \"Page N\"; the accent frame follows the canvas's "
                + "current page; a turned page's thumbnail turns and undo brings the upright one back; a folded rail renders nothing; " + report);
        }
        catch (Exception error) { File.AppendAllText(log, "FAIL " + error); }
        finally { _window.Close(); }
    }
}

public sealed partial class MainWindow
{
    internal async Task<string> PageRailSmokeAsync()
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        async Task Wait(Func<bool> predicate, string message, int tries = 400)
        {
            for (var i = 0; i < tries && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), message);
        }
        WriteableBitmap? Picture(int index) => _railRows[index].Image.Source as WriteableBitmap;
        bool Accented(int index) => _railRows[index].Frame.BorderBrush is SolidColorBrush brush
            && FocusedPageBorderBrush() is SolidColorBrush accent && brush.Color == accent.Color;

        await Wait(() => Content.XamlRoot is not null, "Window not loaded");
        // Optional, and first: a long document, for the timings and the far
        // rows. After the turn and undo below, opening another document would
        // stop at the unsaved-changes prompt.
        var longDocument = Environment.GetEnvironmentVariable("VITELA_RAIL_PERF_PDF") is { Length: > 0 } path
            ? " " + await PageRailLongDocumentAsync(path, (predicate, message, tries) => Wait(predicate, message, tries))
            : "";
        var clock = Stopwatch.StartNew();
        await OpenDocumentAsync("Vitela sample.pdf", await File.ReadAllBytesAsync(SamplePath));
        await Wait(() => _railRows.Count > 0 && RailVisibleRows() is not null, "The rail has no laid-out rows");
        var count = _railRows.Count;
        Check(count >= 2 && count == _slots.Count, $"One rail row per page ({count} rows, {_slots.Count} pages)");
        var visible = RailVisibleRows()!.Value;
        await Wait(() => Enumerable.Range(visible.First, visible.Last - visible.First + 1).All(index => Picture(index) is not null),
            "Every row on screen gets a thumbnail");
        var firstPainted = clock.ElapsedMilliseconds;

        // Page-shaped, the number under it, the name a screen reader reads.
        for (var index = visible.First; index <= visible.Last; index++)
        {
            var page = _session!.Pages[index];
            var (width, height) = RailWindow.ThumbnailSize(page.WidthPt, page.HeightPt);
            var image = _railRows[index].Image;
            Check(image.Width == width && image.Height == height, $"Row {index + 1}'s box is {image.Width}x{image.Height}, not {width}x{height}");
            var bitmap = Picture(index)!;
            Check(Math.Abs((double)bitmap.PixelHeight / bitmap.PixelWidth - page.HeightPt / page.WidthPt) < 0.05,
                $"Row {index + 1}'s thumbnail is {bitmap.PixelWidth}x{bitmap.PixelHeight}, not the page's shape");
            Check(bitmap.PixelWidth <= Math.Ceiling(RailWindow.ThumbnailWidth * RailScale()) + 1, $"Row {index + 1} rendered {bitmap.PixelWidth}px wide for a {RailWindow.ThumbnailWidth} DIP box");
            var peer = FrameworkElementAutomationPeer.CreatePeerForElement(_railRows[index].Item);
            Check(peer?.GetName() == $"Page {index + 1}", $"Row {index + 1}'s accessible name: '{peer?.GetName()}'");
        }
        var far = RailWindow.Kept(count, visible);
        Check(Enumerable.Range(0, count).Where(index => !far.Contains(index)).All(index => Picture(index) is null),
            "Rows far from the viewport stay empty");

        // The accent frame follows the canvas.
        await Wait(() => Accented(0) && Enumerable.Range(1, count - 1).All(index => !Accented(index)), "Page 1 alone has the accent frame");
        NavigateToPage(1);
        await Wait(() => _firstVisiblePage == 1, "The canvas did not turn to page 2");
        await Wait(() => Accented(1) && !Accented(0), "The accent frame did not follow the canvas to page 2");
        Check(PageNavigationList.SelectedIndex == 1, "The rail selects the current page");

        // A turned page is rendered again, and an undo brings it back upright.
        var upright = Picture(1)!;
        var uprightShape = upright.PixelHeight > upright.PixelWidth;
        Check(upright.PixelHeight != upright.PixelWidth, "The sample's page 2 must not be square");
        await RotateShownPageAsync(1, 90);
        await Wait(() => Picture(1) is { } turned && !ReferenceEquals(turned, upright) && (turned.PixelHeight > turned.PixelWidth) != uprightShape,
            "Page 2's thumbnail did not turn with the page");
        var turnedPicture = Picture(1)!;
        Check(_railRows[1].Image.Width == RailWindow.ThumbnailWidth && _railRows[1].Image.Height == RailWindow.ThumbnailSize(_session!.Pages[1].WidthPt, _session.Pages[1].HeightPt).Height,
            "The turned page's box takes the turned shape");
        await ApplyHistoryAndMetadataAsync(undo: true);
        await Wait(() => Picture(1) is { } back && !ReferenceEquals(back, turnedPicture) && (back.PixelHeight > back.PixelWidth) == uprightShape,
            "Undo did not bring page 2's upright thumbnail back");

        // A folded rail renders nothing, and opening it again paints it.
        SetPagesPanelVisible(false);
        await Wait(() => PagesSidebar.Visibility == Visibility.Collapsed, "The rail did not fold");
        ResetPageThumbnails();
        await Task.Delay(750);
        Check(_thumbnails.Count == 0, $"A folded rail rendered {_thumbnails.Count} thumbnails");
        SetPagesPanelVisible(true);
        await Wait(() => _thumbnails.Count > 0 && RailVisibleRows() is { } shown && Picture(shown.First) is not null, "The reopened rail was not painted");
        return $"{count} pages; first rows painted {firstPainted} ms after the open began; {_thumbnails.Count} thumbnails cached at the end." + longDocument;
    }

    private async Task<string> PageRailLongDocumentAsync(string path, Func<Func<bool>, string, int, Task> wait)
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        bool Painted(int index) => _railRows[index].Image.Source is not null;
        bool AllVisiblePainted() => RailVisibleRows() is { } shown && Enumerable.Range(shown.First, shown.Last - shown.First + 1).All(Painted);

        var clock = Stopwatch.StartNew();
        await OpenDocumentAsync(Path.GetFileName(path), await File.ReadAllBytesAsync(path));
        await wait(() => _railRows.Count == _slots.Count && _railRows.Count > 0 && AllVisiblePainted(), "The long document's first rows were not painted", 800);
        var opened = clock.ElapsedMilliseconds;
        var count = _railRows.Count;

        clock.Restart();
        RebuildPageNavigation();
        var rebuild = clock.ElapsedMilliseconds;
        SyncPageNavigation();

        var middle = count / 2;
        clock.Restart();
        PageNavigationList.ScrollIntoView(_railRows[middle].Item, ScrollIntoViewAlignment.Leading);
        await wait(() => RailVisibleRows() is { } shown && shown.Contains(middle) && AllVisiblePainted(), "The middle of the rail was not painted", 800);
        var scrolled = clock.ElapsedMilliseconds;
        var visible = RailVisibleRows()!.Value;
        var kept = RailWindow.Kept(count, visible);
        var painted = Enumerable.Range(0, count).Where(Painted).ToArray();
        Check(painted.All(kept.Contains), $"Rows outside {kept.First + 1}–{kept.Last + 1} still hold a thumbnail: {string.Join(", ", painted.Where(index => !kept.Contains(index)).Take(5).Select(index => index + 1))}");
        return $"Long document: {count} pages; open to first rows painted {opened} ms; rebuilding the {count} rows {rebuild} ms; "
            + $"rail scrolled to page {middle + 1} and painted in {scrolled} ms; {painted.Length} rows hold a thumbnail, {_thumbnails.Count} cached.";
    }
}
