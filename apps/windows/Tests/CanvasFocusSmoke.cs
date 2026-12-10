using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// Opt-in native-input harness: the page view became a tab stop so Enter in
/// the page field can hand it the focus. A real click on the blank canvas
/// beside a page, while the retype editor is open, must not take the
/// keyboard away from the editor or lose its text. Run it on an interactive
/// desktop without touching the keyboard or mouse until it exits. Set
/// VITELA_SMOKE_OUTPUT to an existing directory for its log.
/// </summary>
public partial class App : Application
{
    private MainWindow? _window;
    public App() => BundledPdfium.PointCoreAtBundledLibrary();
    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var output = Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")
            ?? throw new InvalidOperationException("Set VITELA_SMOKE_OUTPUT to an existing directory.");
        var log = Path.Combine(output, "canvas-focus-smoke.log");
        File.WriteAllText(log, "");
        UnhandledException += (_, error) => File.AppendAllText(log, "\nUNHANDLED " + error.Exception);
        _window = new MainWindow();
        _window.Activate();
        try
        {
            var report = await _window.CanvasFocusSmokeAsync();
            File.AppendAllText(log, "PASS a real click on the blank canvas beside the page, with the retype editor open, leaves the editor open with its typed text and the keyboard in it; a click on the page beside the editor leaves the keyboard there too; the current page handed the focus keeps it on a blank click and stays the single Tab stop when the focus moves on; " + report);
        }
        catch (Exception error) { File.AppendAllText(log, "FAIL " + error); }
        finally { _window.Close(); }
    }
}

public sealed partial class MainWindow
{
    internal async Task<string> CanvasFocusSmokeAsync()
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        async Task Wait(Func<bool> predicate, string message)
        {
            for (var i = 0; i < 200 && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), message);
        }
        object? Focused() => FocusManager.GetFocusedElement(Content.XamlRoot);

        await Wait(() => Content.XamlRoot is not null, "Window not loaded");
        await OpenDocumentAsync("Vitela sample.pdf", await File.ReadAllBytesAsync(SamplePath));
        await Wait(() => PageScroller.ViewportHeight > 0 && _slots.Count > 0 && _slots[0].Scale > 0, "Pages were not laid out");
        // Half size: the page no longer fills the width, so there is blank canvas beside it.
        ApplyZoom(ZoomSetting.Custom(0.5));
        PageScroller.UpdateLayout();
        SetContentEditMode(true);
        await Wait(() => _contentEditMode, "Edit content mode");
        var content = await EnsurePageContentAsync(0) ?? throw new InvalidOperationException("Page 1 has no content");
        var block = content.TextBlocks.First(candidate => candidate.Text.Trim().Length > 2);
        SelectTextBlock(block);
        await RetypeSelectedTextBlockAsync();
        await Wait(() => _pump.Box is not null, "The retype editor did not open");
        var editor = _pump.Box!;
        var box = editor.Box;
        await CanvasFocusSetForegroundAsync();
        box.Focus(FocusState.Programmatic);
        await Wait(() => ReferenceEquals(Focused(), box), "The editor's box must hold the focus");

        await CanvasFocusKeyAsync(0x51); // Q
        await Wait(() => box.Text.Contains('q', StringComparison.OrdinalIgnoreCase), $"Typing did not reach the editor: '{box.Text}'");
        var typed = box.Text;

        // The blank canvas left of page 1, halfway down its first screenful.
        var pageLeft = _slots[0].Container.TransformToVisual(PageScroller).TransformPoint(new global::Windows.Foundation.Point(0, 0));
        Check(pageLeft.X > 24, $"No blank canvas beside the page ({pageLeft.X})");
        var blank = new global::Windows.Foundation.Point(pageLeft.X / 2, Math.Min(PageScroller.ViewportHeight / 2, pageLeft.Y + 120));
        await CanvasFocusClickAsync(blank);
        await Task.Delay(400);
        var afterClick = Focused();
        Check(ReferenceEquals(_pump.Box, editor), "A click on the blank canvas closed the editor");
        Check(box.Text == typed, $"A click on the blank canvas changed the editor's text: '{box.Text}' from '{typed}'");
        Check(ReferenceEquals(afterClick, box), $"A click on the blank canvas took the focus from the editor to {afterClick}");

        await CanvasFocusKeyAsync(0x5A); // Z
        await Wait(() => box.Text.Length == typed.Length + 1, $"Typing after the click did not reach the editor: '{box.Text}'");

        // A click on the page itself, beside the open editor, leaves the keyboard in it too:
        // the current page is the canvas's Tab stop, but takes the focus only from the keyboard.
        Check(_slots[0].Container.IsTabStop, "The page on screen is the canvas's Tab stop");
        var onPage = new global::Windows.Foundation.Point(pageLeft.X + 12, blank.Y);
        await CanvasFocusClickAsync(onPage);
        await Task.Delay(400);
        Check(ReferenceEquals(Focused(), box), $"A click on the page took the focus from the editor to {Focused()}");

        // Handed the focus (Enter in the page field), the current page keeps it on a blank
        // click and stays the canvas's only Tab stop once the focus moves on.
        Check(FocusPageView() && ReferenceEquals(Focused(), _slots[0].Container), "The current page takes the focus it is handed");
        await CanvasFocusClickAsync(blank);
        await Task.Delay(300);
        Check(ReferenceEquals(Focused(), _slots[0].Container), $"A blank click keeps the handed focus, not {Focused()}");
        box.Focus(FocusState.Programmatic);
        await Wait(() => ReferenceEquals(Focused(), box), "The editor takes the focus back");
        Check(!PageScroller.IsTabStop && _slots.Count(slot => slot.Container.IsTabStop) == 1 && _slots[0].Container.IsTabStop,
            "Leaving the page keeps it the canvas's single Tab stop");
        CancelContentEditor();
        return $"editor text '{box.Text}'.";
    }

    private async Task CanvasFocusClickAsync(global::Windows.Foundation.Point target)
    {
        var point = PageScroller.TransformToVisual(null).TransformPoint(target);
        var scale = Content.XamlRoot.RasterizationScale;
        var screen = new CanvasFocusPoint { X = (int)Math.Round(point.X * scale), Y = (int)Math.Round(point.Y * scale) };
        if (!CanvasFocusClientToScreen(WinRT.Interop.WindowNative.GetWindowHandle(this), ref screen) || !CanvasFocusSetCursorPos(screen.X, screen.Y))
            throw new InvalidOperationException("Could not position the native pointer.");
        // A small relative nudge there and back is real mouse movement.
        CanvasFocusSend(new CanvasFocusInput { Data = new CanvasFocusInputData { Mouse = new CanvasFocusMouse { X = 4, Flags = 0x0001 } } });
        CanvasFocusSend(new CanvasFocusInput { Data = new CanvasFocusInputData { Mouse = new CanvasFocusMouse { X = -4, Flags = 0x0001 } } });
        await Task.Delay(150);
        CanvasFocusSend(new CanvasFocusInput { Data = new CanvasFocusInputData { Mouse = new CanvasFocusMouse { Flags = 0x0002 } } });
        await Task.Delay(80);
        CanvasFocusSend(new CanvasFocusInput { Data = new CanvasFocusInputData { Mouse = new CanvasFocusMouse { Flags = 0x0004 } } });
        await Task.Delay(150);
    }

    private async Task CanvasFocusKeyAsync(ushort key)
    {
        CanvasFocusSend(new CanvasFocusInput { Type = 1, Data = new CanvasFocusInputData { Key = new CanvasFocusKey { VirtualKey = key } } });
        CanvasFocusSend(new CanvasFocusInput { Type = 1, Data = new CanvasFocusInputData { Key = new CanvasFocusKey { VirtualKey = key, Flags = 0x0002 } } });
        await Task.Delay(200);
    }

    /// <summary>Raises the window, retrying while it is still being activated after launch.</summary>
    private async Task CanvasFocusSetForegroundAsync()
    {
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(this);
        for (var attempt = 0; attempt < 100 && CanvasFocusGetForegroundWindow() != handle; attempt++)
        {
            CanvasFocusSetForegroundWindow(handle);
            await Task.Delay(50);
        }
        if (CanvasFocusGetForegroundWindow() != handle)
            throw new InvalidOperationException("The smoke window is not in the foreground; native input would go elsewhere.");
    }

    private static void CanvasFocusSend(CanvasFocusInput input)
    {
        if (CanvasFocusSendInput(1, [input], Marshal.SizeOf<CanvasFocusInput>()) != 1) throw new InvalidOperationException("Native input injection failed.");
    }

    [StructLayout(LayoutKind.Sequential)] private struct CanvasFocusPoint { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] private struct CanvasFocusInput { public uint Type; public CanvasFocusInputData Data; }
    [StructLayout(LayoutKind.Explicit)] private struct CanvasFocusInputData
    {
        [FieldOffset(0)] public CanvasFocusMouse Mouse;
        [FieldOffset(0)] public CanvasFocusKey Key;
    }
    [StructLayout(LayoutKind.Sequential)] private struct CanvasFocusMouse { public int X, Y; public uint Data, Flags, Time; public nuint Extra; }
    [StructLayout(LayoutKind.Sequential)] private struct CanvasFocusKey { public ushort VirtualKey, Scan; public uint Flags, Time; public nuint Extra; }
    [DllImport("user32.dll", EntryPoint = "SendInput", SetLastError = true)] private static extern uint CanvasFocusSendInput(uint count, CanvasFocusInput[] inputs, int size);
    [DllImport("user32.dll", EntryPoint = "ClientToScreen")] private static extern bool CanvasFocusClientToScreen(nint window, ref CanvasFocusPoint point);
    [DllImport("user32.dll", EntryPoint = "SetCursorPos")] private static extern bool CanvasFocusSetCursorPos(int x, int y);
    [DllImport("user32.dll", EntryPoint = "SetForegroundWindow")] private static extern bool CanvasFocusSetForegroundWindow(nint window);
    [DllImport("user32.dll", EntryPoint = "GetForegroundWindow")] private static extern nint CanvasFocusGetForegroundWindow();
}
