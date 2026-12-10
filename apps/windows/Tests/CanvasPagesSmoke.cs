using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// Opt-in native-input harness for the canvas pages (GTK #739): the canvas
/// and each page carry their accessible names, Tab from the control before
/// the canvas lands on the page on screen and the next Tab leaves the canvas,
/// and Alt+Page Down / Alt+Page Up turn the page and move the focus with it
/// without touching the horizontal scroll. Keys are injected with SendInput.
/// Run it on an interactive desktop without touching the keyboard or mouse
/// until it exits. Set VITELA_SMOKE_OUTPUT to an existing directory for its log.
/// </summary>
public partial class App : Application
{
    private MainWindow? _window;
    public App() => BundledPdfium.PointCoreAtBundledLibrary();
    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var output = Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")
            ?? throw new InvalidOperationException("Set VITELA_SMOKE_OUTPUT to an existing directory.");
        var log = Path.Combine(output, "canvas-pages-smoke.log");
        File.WriteAllText(log, "");
        UnhandledException += (_, error) => File.AppendAllText(log, "\nUNHANDLED " + error.Exception);
        _window = new MainWindow();
        _window.Activate();
        try
        {
            var report = await _window.CanvasPagesSmokeAsync();
            File.AppendAllText(log, "PASS the canvas is \"Document pages\" and each page a group \"Page N of M\"; injected Tab from the control before the canvas "
                + "lands on the page on screen without scrolling and the next Tab leaves the canvas; injected Alt+Page Down turns to page 2 with the focus "
                + "there and the horizontal offset unchanged, Alt+Page Up back to page 1; one page is the Tab stop throughout; " + report);
        }
        catch (Exception error) { File.AppendAllText(log, "FAIL " + error); }
        finally { _window.Close(); }
    }
}

public sealed partial class MainWindow
{
    private const ushort CanvasPagesVkTab = 0x09, CanvasPagesVkShift = 0x10, CanvasPagesVkMenu = 0x12,
        CanvasPagesVkPrior = 0x21, CanvasPagesVkNext = 0x22;

    internal async Task<string> CanvasPagesSmokeAsync()
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        async Task Wait(Func<bool> predicate, string message)
        {
            for (var i = 0; i < 200 && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), message);
        }
        object? Focused() => FocusManager.GetFocusedElement(Content.XamlRoot);
        bool InsideCanvas(object? element)
        {
            for (var node = element as DependencyObject; node is not null; node = VisualTreeHelper.GetParent(node))
                if (ReferenceEquals(node, PageScroller)) return true;
            return false;
        }
        int TabStops() => _slots.Count(slot => slot.Container.IsTabStop);
        string Describe(object? element) => element is FrameworkElement framework
            ? $"{framework.GetType().Name} '{framework.Name}' '{Microsoft.UI.Xaml.Automation.AutomationProperties.GetName(framework)}'"
            : $"{element}";

        await Wait(() => Content.XamlRoot is not null, "Window not loaded");
        await OpenDocumentAsync("Vitela sample.pdf", await File.ReadAllBytesAsync(SamplePath));
        await Wait(() => PageScroller.ViewportHeight > 0 && _slots.Count > 0 && _slots[0].Scale > 0, "Pages were not laid out");
        var count = _slots.Count;
        Check(count >= 2, "The sample needs two pages to turn");

        // The names a screen reader reads.
        var canvasPeer = FrameworkElementAutomationPeer.CreatePeerForElement(PageScroller);
        Check(canvasPeer?.GetName() == "Document pages", $"The canvas's accessible name: '{canvasPeer?.GetName()}'");
        for (var index = 0; index < count; index++)
        {
            var peer = FrameworkElementAutomationPeer.CreatePeerForElement(_slots[index].Container);
            Check(peer is not null, $"Page {index + 1} has no automation peer");
            Check(peer!.GetName() == $"Page {index + 1} of {count}", $"Page {index + 1}'s accessible name: '{peer.GetName()}'");
            Check(peer.GetAutomationControlType() == AutomationControlType.Group, $"Page {index + 1} is a {peer.GetAutomationControlType()}, not a group");
        }
        Check(TabStops() == 1 && _slots[0].Container.IsTabStop && !PageScroller.IsTabStop, "The first page on screen is the canvas's single Tab stop");

        // Twice the size: the page is wider than the view, so there is a horizontal offset to keep.
        ApplyZoom(ZoomSetting.Custom(2.0));
        PageScroller.UpdateLayout();
        await Wait(() => PageScroller.ScrollableWidth > 40, $"The page must be wider than the view ({PageScroller.ScrollableWidth})");
        var middle = Math.Round(PageScroller.ScrollableWidth / 2);
        PageScroller.ChangeView(middle, 0, null, disableAnimation: true);
        await Wait(() => Math.Abs(PageScroller.HorizontalOffset - middle) < 1 && PageScroller.VerticalOffset < 1, "The view did not scroll to the page's middle");
        await Task.Delay(200);
        Check(_firstVisiblePage == 0 && _slots[0].Container.IsTabStop && TabStops() == 1, "Page 1 is still the Tab stop");

        // Tab from the control before the canvas: page 1, where the view already is.
        await CanvasPagesSetForegroundAsync();
        Check(FocusPageView() && ReferenceEquals(Focused(), _slots[0].Container), "The current page takes the focus it is handed");
        await CanvasPagesChordAsync(CanvasPagesVkShift, CanvasPagesVkTab);
        await Wait(() => !InsideCanvas(Focused()), $"Shift+Tab must leave the canvas, not stay on {Describe(Focused())}");
        var before = Focused();
        var beforeName = Describe(before);
        var (left, top) = (PageScroller.HorizontalOffset, PageScroller.VerticalOffset);
        await CanvasPagesKeyAsync(CanvasPagesVkTab);
        await Wait(() => ReferenceEquals(Focused(), _slots[0].Container), $"Tab from {beforeName} must land on page 1, not {Describe(Focused())}");
        await Task.Delay(300);
        Check(Math.Abs(PageScroller.HorizontalOffset - left) < 1 && Math.Abs(PageScroller.VerticalOffset - top) < 1,
            $"Tabbing to the page scrolled the view: ({left}, {top}) to ({PageScroller.HorizontalOffset}, {PageScroller.VerticalOffset})");
        await CanvasPagesKeyAsync(CanvasPagesVkTab);
        await Wait(() => !InsideCanvas(Focused()), $"The next Tab must leave the canvas, not walk to {Describe(Focused())}");
        var after = Describe(Focused());
        await CanvasPagesChordAsync(CanvasPagesVkShift, CanvasPagesVkTab);
        await Wait(() => ReferenceEquals(Focused(), _slots[0].Container), $"Shift+Tab back must land on page 1, not {Describe(Focused())}");

        // Alt+Page Down: page 2 at the top, with the focus, the horizontal offset where it was.
        left = PageScroller.HorizontalOffset;
        await CanvasPagesChordAsync(CanvasPagesVkMenu, CanvasPagesVkNext);
        await Wait(() => ReferenceEquals(Focused(), _slots[1].Container), $"Alt+Page Down must focus page 2, not {Describe(Focused())}");
        await Wait(() => _firstVisiblePage == 1, $"Alt+Page Down must turn to page 2 ({_firstVisiblePage + 1})");
        await Task.Delay(300);
        Check(Math.Abs(PageScroller.HorizontalOffset - left) < 1, $"Alt+Page Down moved the horizontal offset from {left} to {PageScroller.HorizontalOffset}");
        Check(TabStops() == 1 && _slots[1].Container.IsTabStop, "Page 2 is now the single Tab stop");

        // Alt+Page Up: back to page 1, the focus with it.
        await CanvasPagesChordAsync(CanvasPagesVkMenu, CanvasPagesVkPrior);
        await Wait(() => ReferenceEquals(Focused(), _slots[0].Container) && _firstVisiblePage == 0,
            $"Alt+Page Up must turn back to page 1 with the focus ({_firstVisiblePage + 1}, {Describe(Focused())})");
        await Task.Delay(300);
        Check(Math.Abs(PageScroller.HorizontalOffset - left) < 1, $"Alt+Page Up moved the horizontal offset from {left} to {PageScroller.HorizontalOffset}");
        Check(TabStops() == 1 && _slots[0].Container.IsTabStop, "Page 1 is the single Tab stop again");
        return $"before the canvas: {beforeName}; after it: {after}; {count} pages.";
    }

    private async Task CanvasPagesChordAsync(ushort modifier, ushort key)
    {
        CanvasPagesSend(modifier, false);
        CanvasPagesSend(key, false);
        CanvasPagesSend(key, true);
        CanvasPagesSend(modifier, true);
        await Task.Delay(250);
    }

    private async Task CanvasPagesKeyAsync(ushort key)
    {
        CanvasPagesSend(key, false);
        CanvasPagesSend(key, true);
        await Task.Delay(250);
    }

    /// <summary>Raises the window, retrying while it is still being activated after launch.</summary>
    private async Task CanvasPagesSetForegroundAsync()
    {
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(this);
        for (var attempt = 0; attempt < 100 && CanvasPagesGetForegroundWindow() != handle; attempt++)
        {
            CanvasPagesSetForegroundWindow(handle);
            await Task.Delay(50);
        }
        if (CanvasPagesGetForegroundWindow() != handle)
            throw new InvalidOperationException("The smoke window is not in the foreground; native keyboard input would go elsewhere.");
    }

    private static void CanvasPagesSend(ushort key, bool up)
    {
        // Page Up/Down are extended keys; without the flag they read as the keypad's.
        var flags = (key is >= 0x21 and <= 0x2E ? 0x0001u : 0u) | (up ? 0x0002u : 0u);
        var input = new CanvasPagesInput { Type = 1, Data = new CanvasPagesInputData { Key = new CanvasPagesKey { VirtualKey = key, Flags = flags } } };
        if (CanvasPagesSendInput(1, [input], Marshal.SizeOf<CanvasPagesInput>()) != 1) throw new InvalidOperationException("Native input injection failed.");
    }

    [StructLayout(LayoutKind.Sequential)] private struct CanvasPagesInput { public uint Type; public CanvasPagesInputData Data; }
    [StructLayout(LayoutKind.Explicit)] private struct CanvasPagesInputData
    {
        [FieldOffset(0)] public CanvasPagesMouse Mouse;
        [FieldOffset(0)] public CanvasPagesKey Key;
    }
    [StructLayout(LayoutKind.Sequential)] private struct CanvasPagesMouse { public int X, Y; public uint Data, Flags, Time; public nuint Extra; }
    [StructLayout(LayoutKind.Sequential)] private struct CanvasPagesKey { public ushort VirtualKey, Scan; public uint Flags, Time; public nuint Extra; }
    [DllImport("user32.dll", EntryPoint = "SendInput", SetLastError = true)] private static extern uint CanvasPagesSendInput(uint count, CanvasPagesInput[] inputs, int size);
    [DllImport("user32.dll", EntryPoint = "SetForegroundWindow")] private static extern bool CanvasPagesSetForegroundWindow(nint window);
    [DllImport("user32.dll", EntryPoint = "GetForegroundWindow")] private static extern nint CanvasPagesGetForegroundWindow();
}
