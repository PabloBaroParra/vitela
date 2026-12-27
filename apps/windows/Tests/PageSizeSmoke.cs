using Microsoft.UI.Xaml;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// Opt-in harness for the status bar's page size (GTK #763). It injects no
/// input and shows its window without activating it, so it can run while the
/// desktop is in use. Set VITELA_SMOKE_OUTPUT to an existing directory for its
/// log.
/// </summary>
public partial class App : Application
{
    private MainWindow? _window;
    public App() => BundledPdfium.PointCoreAtBundledLibrary();
    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var output = Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")
            ?? throw new InvalidOperationException("Set VITELA_SMOKE_OUTPUT to an existing directory.");
        var log = Path.Combine(output, "page-size-smoke.log");
        File.WriteAllText(log, "");
        UnhandledException += (_, error) => File.AppendAllText(log, "\nUNHANDLED " + error.Exception);
        _window = new MainWindow();
        _window.AppWindow.Show(activateWindow: false);
        try
        {
            await _window.PageSizeSmokeAsync();
            File.AppendAllText(log, "PASS the status bar shows the page size in the editor, a long message neither replaces nor pushes it out, and Home hides it.");
        }
        catch (Exception error) { File.AppendAllText(log, "FAIL " + error); }
        finally { _window.Close(); }
    }
}

public sealed partial class MainWindow
{
    internal async Task PageSizeSmokeAsync()
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        async Task Wait(Func<bool> predicate, string message)
        {
            for (var i = 0; i < 200 && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), message);
        }

        await Wait(() => Content.XamlRoot is not null, "Window not loaded");
        Check(PageDimensionsText.Visibility == Visibility.Collapsed, "Home has no page to measure");
        await OpenDocumentAsync("Vitela sample.pdf", await File.ReadAllBytesAsync(SamplePath));
        await Wait(() => PageScroller.ViewportHeight > 0 && PageDimensionsText.Text.Length > 0, "The page size never appeared");
        var page = _session!.Pages[0];
        var expected = PageSizeText.Display(page.WidthPt, page.HeightPt);
        Check(PageDimensionsText.Text == expected && PageDimensionsText.ActualWidth > 0, $"Expected {expected} on screen, got '{PageDimensionsText.Text}'");

        AnnotationStatus.Text = new string('m', 2000);
        UpdateViewport(intermediate: false);
        await Task.Delay(100);
        Check(PageDimensionsText.Text == expected, "A message replaced the page size");
        var right = PageDimensionsText.TransformToVisual(Content).TransformPoint(new(PageDimensionsText.ActualWidth, 0)).X;
        Check(PageDimensionsText.ActualWidth > 0 && right <= Content.XamlRoot.Size.Width, "A long message pushed the page size out of the window");

        ShowHomeView();
        await Wait(() => PageDimensionsText.Visibility == Visibility.Collapsed, "Home still shows a page size");
        ShowEditorView();
        await Wait(() => PageDimensionsText.Visibility == Visibility.Visible, "The editor lost the page size");
        Check(PageDimensionsText.Text == expected, "Coming back changed the page size");
    }
}
