using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// Opt-in native-input harness for the toolbar's page number field and zoom
/// presets (GTK #733). Keys are injected with SendInput, so Ctrl+L reaches the
/// window's accelerator and digits, Enter and Escape reach the field through
/// its own keyboard path. Run it on an interactive desktop without touching
/// the keyboard or mouse until it exits. Set VITELA_SMOKE_OUTPUT to an
/// existing directory for its log.
/// </summary>
public partial class App : Application
{
    private MainWindow? _window;
    public App() => BundledPdfium.PointCoreAtBundledLibrary();
    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var output = Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")
            ?? throw new InvalidOperationException("Set VITELA_SMOKE_OUTPUT to an existing directory.");
        var log = Path.Combine(output, "page-field-smoke.log");
        File.WriteAllText(log, "");
        UnhandledException += (_, error) => File.AppendAllText(log, "\nUNHANDLED " + error.Exception);
        _window = new MainWindow();
        _window.Activate();
        try
        {
            await _window.PageFieldSmokeAsync();
            File.AppendAllText(log,
                "PASS injected Ctrl+L focuses the page field with its number selected; typed last page + Enter goes there and the canvas takes the focus; Ctrl+Home/Down/End from the focused canvas jump pages; " +
                "a scroll keeps a number being typed; Escape puts the current page back and leaves for the canvas; Enter on page 0 puts it back and keeps the field selected; " +
                "the zoom menu's 200% and Fit page presets apply.");
        }
        catch (Exception error) { File.AppendAllText(log, "FAIL " + error); }
        finally { _window.Close(); }
    }
}

public sealed partial class MainWindow
{
    private const ushort PageFieldVkControl = 0x11, PageFieldVkL = 0x4C, PageFieldVkReturn = 0x0D, PageFieldVkEscape = 0x1B,
        PageFieldVkHome = 0x24, PageFieldVkEnd = 0x23, PageFieldVkDown = 0x28;

    internal async Task PageFieldSmokeAsync()
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        async Task Wait(Func<bool> predicate, string message)
        {
            for (var i = 0; i < 200 && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), message);
        }
        object? Focused() => FocusManager.GetFocusedElement(Content.XamlRoot);
        bool Selected() => PageField.SelectionStart == 0 && PageField.SelectionLength == PageField.Text.Length && PageField.Text.Length > 0;

        await Wait(() => Content.XamlRoot is not null, "Window not loaded");
        await OpenDocumentAsync("Vitela sample.pdf", await File.ReadAllBytesAsync(SamplePath));
        await Wait(() => PageScroller.ViewportHeight > 0 && PageField.IsEnabled && ZoomMenuButton.IsEnabled, "The page field never became usable");
        var count = _slots.Count;
        Check(count >= 2, "The sample needs two pages to go somewhere");
        Check(PageField.Text == "1" && PageTotal.Text == $"of {count}", $"The field must read 1 of {count}: '{PageField.Text}' '{PageTotal.Text}'");
        Check(Microsoft.UI.Xaml.Automation.AutomationProperties.GetName(PageField) == "Go to page", "The field needs its accessible name");
        await PageFieldSetForegroundAsync();
        PageScroller.Focus(FocusState.Programmatic);
        await Wait(() => ReferenceEquals(Focused(), PageScroller), "The canvas did not take the focus to start from");

        // Ctrl+L: the field, its number selected.
        await PageFieldCtrlAsync(PageFieldVkL);
        await Wait(() => ReferenceEquals(Focused(), PageField) && Selected(), "Ctrl+L did not focus the field with its number selected");

        // The last page's number, Enter: there, and the canvas has the focus.
        var last = count.ToString(System.Globalization.CultureInfo.InvariantCulture);
        await PageFieldTypeAsync(last);
        Check(PageField.Text == last, $"Typing replaced the selection: '{PageField.Text}'");
        await PageFieldKeyAsync(PageFieldVkReturn);
        await Wait(() => _firstVisiblePage == count - 1, $"Enter on {last} did not go to the last page ({_firstVisiblePage + 1})");
        await Wait(() => ReferenceEquals(Focused(), PageScroller), $"Enter must hand the focus to the canvas, not {Focused()}");
        Check(PageField.Text == last, $"The field shows the page it went to: '{PageField.Text}'");

        // From the focused canvas the page keys stay the toolbar's: Ctrl+Home to the first
        // page, Ctrl+Down one page on, not a line of scrolling the scroller would make of it.
        await PageFieldCtrlAsync(PageFieldVkHome);
        await Wait(() => _firstVisiblePage == 0, $"Ctrl+Home from the canvas must go to the first page ({_firstVisiblePage + 1})");
        await PageFieldCtrlAsync(PageFieldVkDown);
        await Wait(() => _firstVisiblePage == 1, $"Ctrl+Down from the canvas must go one page on ({_firstVisiblePage + 1})");
        Check(ReferenceEquals(Focused(), PageScroller), "The page keys leave the focus on the canvas");
        await PageFieldCtrlAsync(PageFieldVkEnd);
        await Wait(() => _firstVisiblePage == count - 1, $"Ctrl+End from the canvas must go to the last page ({_firstVisiblePage + 1})");

        // A scroll while a number is being typed leaves it alone; Escape puts the page back.
        await PageFieldCtrlAsync(PageFieldVkL);
        await Wait(() => ReferenceEquals(Focused(), PageField) && Selected(), "Ctrl+L again");
        await PageFieldTypeAsync("1");
        NavigateToPage(0);
        await Task.Delay(300);
        Check(_firstVisiblePage == 0, "The programmatic scroll went to page 1");
        Check(PageField.Text == "1" && ReferenceEquals(Focused(), PageField), "Still typing");
        PageField.Text = "";
        await PageFieldTypeAsync("2");
        NavigateToPage(count - 1);
        await Task.Delay(300);
        Check(PageField.Text == "2", $"A scroll overwrote the number being typed: '{PageField.Text}'");
        await PageFieldKeyAsync(PageFieldVkEscape);
        await Wait(() => ReferenceEquals(Focused(), PageScroller), "Escape must hand the focus to the canvas");
        Check(PageField.Text == last && _firstVisiblePage == count - 1, $"Escape must put the current page back and go nowhere: '{PageField.Text}'");

        // Enter on a page that does not exist: the current page back, still selected, still focused.
        await PageFieldCtrlAsync(PageFieldVkL);
        await Wait(() => ReferenceEquals(Focused(), PageField) && Selected(), "Ctrl+L a third time");
        await PageFieldTypeAsync("0");
        await PageFieldKeyAsync(PageFieldVkReturn);
        await Wait(() => PageField.Text == last && Selected(), $"Enter on 0 must put the current page back selected: '{PageField.Text}'");
        Check(ReferenceEquals(Focused(), PageField) && _firstVisiblePage == count - 1, "Enter on 0 keeps the field and the page");
        await PageFieldKeyAsync(PageFieldVkEscape);
        await Wait(() => ReferenceEquals(Focused(), PageScroller), "Escape after the retry");

        // The zoom percentage's presets, through the menu itself.
        await PageFieldPickZoomAsync("200");
        await Wait(() => _zoom == ZoomSetting.Custom(2.0) && ZoomLevel.Text == "200%", $"200% did not apply: {_zoom} {ZoomLevel.Text}");
        await PageFieldPickZoomAsync("fit-page");
        await Wait(() => _zoom == ZoomSetting.FitPage, $"Fit page did not apply: {_zoom}");
        var menu = (MenuFlyout)ZoomMenuButton.Flyout;
        Check(string.Join(",", menu.Items.Cast<MenuFlyoutItem>().Select(item => item.Text))
            == "Fit width,Fit page,50%,75%,100%,125%,150%,200%,300%,400%", "The menu lists the presets in order");
    }

    private async Task PageFieldPickZoomAsync(string id)
    {
        var menu = (MenuFlyout)ZoomMenuButton.Flyout;
        ((IInvokeProvider)FrameworkElementAutomationPeer.CreatePeerForElement(ZoomMenuButton)).Invoke();
        for (var i = 0; i < 80 && !menu.IsOpen; i++) await Task.Delay(25);
        if (!menu.IsOpen) throw new InvalidOperationException("The zoom percentage did not open its menu");
        var item = menu.Items.Cast<MenuFlyoutItem>().Single(entry => (string)entry.Tag == id);
        await Task.Delay(150);
        ((IInvokeProvider)FrameworkElementAutomationPeer.CreatePeerForElement(item)).Invoke();
        for (var i = 0; i < 80 && menu.IsOpen; i++) await Task.Delay(25);
        await Task.Delay(150);
    }

    private async Task PageFieldTypeAsync(string digits)
    {
        foreach (var digit in digits) await PageFieldKeyAsync((ushort)digit);
    }

    private async Task PageFieldCtrlAsync(ushort key)
    {
        PageFieldSend(PageFieldVkControl, false);
        PageFieldSend(key, false);
        PageFieldSend(key, true);
        PageFieldSend(PageFieldVkControl, true);
        await Task.Delay(250);
    }

    private async Task PageFieldKeyAsync(ushort key)
    {
        PageFieldSend(key, false);
        PageFieldSend(key, true);
        await Task.Delay(200);
    }

    /// <summary>Raises the window, retrying while it is still being activated after launch.</summary>
    private async Task PageFieldSetForegroundAsync()
    {
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(this);
        for (var attempt = 0; attempt < 100 && PageFieldGetForegroundWindow() != handle; attempt++)
        {
            PageFieldSetForegroundWindow(handle);
            await Task.Delay(50);
        }
        if (PageFieldGetForegroundWindow() != handle)
            throw new InvalidOperationException("The smoke window is not in the foreground; native keyboard input would go elsewhere.");
    }

    private static void PageFieldSend(ushort key, bool up)
    {
        // The arrows, Home and End are extended keys; without the flag they read as the keypad's.
        var flags = (key is >= 0x21 and <= 0x2E ? 0x0001u : 0u) | (up ? 0x0002u : 0u);
        var input = new PageFieldInputRecord { Type = 1, Data = new PageFieldInputData { Key = new PageFieldKey { VirtualKey = key, Flags = flags } } };
        if (PageFieldSendInput(1, [input], Marshal.SizeOf<PageFieldInputRecord>()) != 1) throw new InvalidOperationException("Native input injection failed.");
    }

    [StructLayout(LayoutKind.Sequential)] private struct PageFieldInputRecord { public uint Type; public PageFieldInputData Data; }
    [StructLayout(LayoutKind.Explicit)] private struct PageFieldInputData
    {
        [FieldOffset(0)] public PageFieldMouse Mouse;
        [FieldOffset(0)] public PageFieldKey Key;
    }
    [StructLayout(LayoutKind.Sequential)] private struct PageFieldMouse { public int X, Y; public uint Data, Flags, Time; public nuint Extra; }
    [StructLayout(LayoutKind.Sequential)] private struct PageFieldKey { public ushort VirtualKey, Scan; public uint Flags, Time; public nuint Extra; }
    [DllImport("user32.dll", EntryPoint = "SendInput", SetLastError = true)] private static extern uint PageFieldSendInput(uint count, PageFieldInputRecord[] inputs, int size);
    [DllImport("user32.dll", EntryPoint = "SetForegroundWindow")] private static extern bool PageFieldSetForegroundWindow(nint window);
    [DllImport("user32.dll", EntryPoint = "GetForegroundWindow")] private static extern nint PageFieldGetForegroundWindow();
}
