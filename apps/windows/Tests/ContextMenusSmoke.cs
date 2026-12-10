using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Pdf.Windows.Facade;
using Point = Windows.Foundation.Point;

namespace Pdf.Windows;

/// <summary>
/// Opt-in native-input harness for the right-click menus: a right-click on a
/// tab and its Close other tabs (an unsaved other tab asked about and
/// discarded), Shift+F10 on a focused Organize page card and its Rotate page
/// right, and a right-click on the page canvas and its Rotate page right.
/// Mouse and keys are injected with SendInput, so the menus open through
/// WinUI's own ContextRequested path. Run it on an idle interactive desktop
/// and leave the keyboard and mouse alone until it exits. Files live under
/// VITELA_SMOKE_OUTPUT, which receives the log.
/// </summary>
public partial class App : Application
{
    private MainWindow? _window;
    public App() => BundledPdfium.PointCoreAtBundledLibrary();
    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var output = Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")
            ?? throw new InvalidOperationException("Set VITELA_SMOKE_OUTPUT to an existing directory.");
        _window = new MainWindow();
        _window.Activate();
        var log = Path.Combine(output, "context-menus-smoke.log");
        try
        {
            await _window.ContextMenusSmokeAsync(output);
            File.WriteAllText(log,
                "PASS right-click on the middle tab, Close other tabs: the clean tab closes, the unsaved one is asked about and discarded, the kept tab is the only one and on screen; " +
                "Shift+F10 on a focused Organize page card opens its menu and Rotate page right turns that page a quarter, one Undo restores it; " +
                "right-click on the first page on the canvas opens the page menu and Rotate page right turns that page only.");
        }
        catch (Exception error) { File.WriteAllText(log, "FAIL " + error); }
        finally { _window.CloseAfterContextMenusSmoke(); }
    }
}

public sealed partial class MainWindow
{
    private const ushort MenuSmokeVkShift = 0x10, MenuSmokeVkF10 = 0x79, MenuSmokeVkDown = 0x28, MenuSmokeVkReturn = 0x0D;

    internal void CloseAfterContextMenusSmoke()
    {
        _approvedClose = true;
        if (!_windowClosed) Close();
    }

    internal async Task ContextMenusSmokeAsync(string output)
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        static IEnumerable<DependencyObject> Descendants(DependencyObject parent)
        {
            yield return parent;
            for (var i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
                foreach (var child in Descendants(VisualTreeHelper.GetChild(parent, i))) yield return child;
        }
        async Task Wait(Func<bool> predicate, string message)
        {
            for (var i = 0; i < 200 && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), message);
        }
        ContentDialog? CurrentDialog() => Content.XamlRoot is { } root
            ? VisualTreeHelper.GetOpenPopupsForXamlRoot(root).SelectMany(popup => Descendants(popup.Child)).OfType<ContentDialog>().FirstOrDefault()
            : null;
        async Task Answer(string title, string button)
        {
            await Wait(() => CurrentDialog()?.Title?.ToString() == title, "Missing modal: " + title);
            var dialog = CurrentDialog()!;
            await Wait(() => Descendants(dialog).OfType<Button>().Any(b => b.Name == button), "Modal buttons not loaded");
            var peer = FrameworkElementAutomationPeer.CreatePeerForElement(Descendants(dialog).OfType<Button>().Single(b => b.Name == button));
            ((IInvokeProvider)peer.GetPattern(PatternInterface.Invoke)).Invoke();
        }
        // Down through the open menu until the entry named label has the focus, then Enter.
        async Task Choose(string label)
        {
            await Wait(() => _contextMenu?.IsOpen == true, "The menu did not open");
            var item = _contextMenu!.Items.OfType<MenuFlyoutItem>().Single(entry => entry.Text == label);
            Check(item.IsEnabled, label + " is disabled");
            for (var i = 0; i < 10 && item.FocusState == FocusState.Unfocused; i++) await MenuSmokeKeyAsync(MenuSmokeVkDown);
            Check(item.FocusState != FocusState.Unfocused, "Down never reached " + label);
            await MenuSmokeKeyAsync(MenuSmokeVkReturn);
            await Wait(() => _contextMenu is null, "The menu did not close after " + label);
        }

        await Wait(() => _shellInitialized && Content.XamlRoot is not null, "Shell not loaded");
        var scratch = Path.Combine(output, "context-menus-smoke-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(scratch);
        string Copy(string name)
        {
            var path = Path.Combine(scratch, name);
            File.Copy(SamplePath, path);
            return path;
        }
        await OpenPathsAsync([Copy("first.pdf"), Copy("second.pdf"), Copy("third.pdf")]);
        await Wait(() => _tabList.Count == 3 && !_tabStripSyncQueued, "Three tabs did not open");
        var keep = _tabList.Ids[1];
        var dirty = _tabList.Ids[2];

        // An unsaved third tab, so Close other tabs has a question to ask.
        await RequestTabActivationAsync(dirty);
        var info = (await _facade.DocumentInfoAsync(_session!.SessionId)).Value!;
        Check((await _facade.SetDocumentInfoAsync(_session.SessionId, info with { Title = "Context menus smoke" })).IsSuccess, "fixture edit");
        SyncTabStrip();
        await Wait(() => !_tabStripSyncQueued && _tabs[dirty].Dirty, "The strip never marked the third tab unsaved");
        await MenuSmokeSetForegroundAsync();

        // 1. Right-click on the second tab, Close other tabs.
        var tab = (FrameworkElement)TabStripPanel.Children[1];
        await MenuSmokeRightClickAsync(tab, new Point(tab.ActualWidth / 2, tab.ActualHeight / 2));
        await Choose("Close other tabs");
        await Answer("Unsaved changes", "SecondaryButton");
        await Wait(() => _tabList.Count == 1, "Close other tabs left other tabs open");
        await Wait(() => _tabList.Active == keep && _session?.DisplayName == "second.pdf", "The kept tab is not on screen");

        // 2. Shift+F10 on a focused Organize page card, Rotate page right.
        await EnterOrganizeViewAsync();
        ShowOrganizeDocuments(false);
        await RefreshOrganizePageSourcesAsync(_thumbnailGeneration);
        await Wait(() => OrganizePagesReady, "Pages never became ready");
        Check(_session!.PageCount >= 2, "The sample needs two pages");
        var before = _session.Pages[1].Turn();
        var firstBefore = _session.Pages[0].Turn();
        OrganizeGrid.UpdateLayout();
        var item = (Control)OrganizeGrid.ContainerFromItem(_organizeCards[1]);
        item.Focus(FocusState.Keyboard);
        await Wait(() => ReferenceEquals(FocusManager.GetFocusedElement(Content.XamlRoot), item), "The card did not take focus");
        await MenuSmokeShiftF10Async();
        await Choose("Rotate page right");
        await Wait(() => OrganizePagesReady && _session!.Pages[1].Turn() == (before + 90) % 360, "Rotate page right did not turn the focused card's page");
        Check(_session!.Pages[0].Turn() == firstBefore, "Only the focused card's page turns");
        await RunOrganizeHistoryAsync(true);
        await Wait(() => _session!.Pages[1].Turn() == before, "One Undo did not restore the page");
        LeaveOrganizeView();
        await Wait(() => PageScroller.Visibility == Visibility.Visible && _slots.Count > 0, "The canvas did not come back");

        // 3. Right-click on the first page of the canvas, Rotate page right.
        PageScroller.ChangeView(0, 0, null, disableAnimation: true);
        await Task.Delay(300);
        var slot = _slots[0];
        var target = new[] { (0.5, 0.5), (0.3, 0.7), (0.7, 0.3), (0.2, 0.2) }
            .Select(f => new Point(slot.Annotations.ActualWidth * f.Item1, Math.Min(slot.Annotations.ActualHeight * f.Item2, PageScroller.ViewportHeight * 0.6)))
            .First(p => HitTest(0, ToPdf(slot, 0, p)) is null);
        var degrees = _session!.Pages.Select(page => page.Turn()).ToArray();
        await MenuSmokeRightClickAsync(slot.Annotations, target);
        await Choose("Rotate page right");
        await Wait(() => _session!.Pages[0].Turn() == (degrees[0] + 90) % 360, "Rotate page right did not turn the page under the pointer");
        Check(_session!.Pages.Skip(1).Select(page => page.Turn()).SequenceEqual(degrees.Skip(1)), "Only the page under the pointer turns");
    }

    private async Task MenuSmokeShiftF10Async()
    {
        MenuSmokeSend(new MenuSmokeInput { Type = 1, Data = new MenuSmokeInputData { Key = new MenuSmokeKey { VirtualKey = MenuSmokeVkShift } } });
        MenuSmokeSend(new MenuSmokeInput { Type = 1, Data = new MenuSmokeInputData { Key = new MenuSmokeKey { VirtualKey = MenuSmokeVkF10 } } });
        MenuSmokeSend(new MenuSmokeInput { Type = 1, Data = new MenuSmokeInputData { Key = new MenuSmokeKey { VirtualKey = MenuSmokeVkF10, Flags = 0x0002 } } });
        MenuSmokeSend(new MenuSmokeInput { Type = 1, Data = new MenuSmokeInputData { Key = new MenuSmokeKey { VirtualKey = MenuSmokeVkShift, Flags = 0x0002 } } });
        await Task.Delay(250);
    }

    private async Task MenuSmokeKeyAsync(ushort key)
    {
        // The arrows are extended keys; without the flag they read as the keypad's.
        var extended = key is >= 0x21 and <= 0x2E ? 0x0001u : 0u;
        MenuSmokeSend(new MenuSmokeInput { Type = 1, Data = new MenuSmokeInputData { Key = new MenuSmokeKey { VirtualKey = key, Flags = extended } } });
        MenuSmokeSend(new MenuSmokeInput { Type = 1, Data = new MenuSmokeInputData { Key = new MenuSmokeKey { VirtualKey = key, Flags = extended | 0x0002 } } });
        await Task.Delay(200);
    }

    private async Task MenuSmokeRightClickAsync(UIElement element, Point target)
    {
        var point = element.TransformToVisual(null).TransformPoint(target);
        var scale = Content.XamlRoot.RasterizationScale;
        var screen = new MenuSmokePoint { X = (int)Math.Round(point.X * scale), Y = (int)Math.Round(point.Y * scale) };
        if (!MenuSmokeClientToScreen(WinRT.Interop.WindowNative.GetWindowHandle(this), ref screen) || !MenuSmokeSetCursorPos(screen.X, screen.Y))
            throw new InvalidOperationException("Could not position the native pointer.");
        // A small relative nudge there and back is real mouse movement.
        MenuSmokeSend(new MenuSmokeInput { Data = new MenuSmokeInputData { Mouse = new MenuSmokeMouse { X = 4, Flags = 0x0001 } } });
        MenuSmokeSend(new MenuSmokeInput { Data = new MenuSmokeInputData { Mouse = new MenuSmokeMouse { X = -4, Flags = 0x0001 } } });
        await Task.Delay(150);
        MenuSmokeSend(new MenuSmokeInput { Data = new MenuSmokeInputData { Mouse = new MenuSmokeMouse { Flags = 0x0008 } } });
        await Task.Delay(80);
        MenuSmokeSend(new MenuSmokeInput { Data = new MenuSmokeInputData { Mouse = new MenuSmokeMouse { Flags = 0x0010 } } });
        await Task.Delay(250);
    }

    /// <summary>Raises the window, retrying while it is still being activated after launch.</summary>
    private async Task MenuSmokeSetForegroundAsync()
    {
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(this);
        for (var attempt = 0; attempt < 100 && MenuSmokeGetForegroundWindow() != handle; attempt++)
        {
            MenuSmokeSetForegroundWindow(handle);
            await Task.Delay(50);
        }
        if (MenuSmokeGetForegroundWindow() != handle)
            throw new InvalidOperationException("The smoke window is not in the foreground; native input would go elsewhere.");
    }

    private static void MenuSmokeSend(MenuSmokeInput input)
    {
        if (MenuSmokeSendInput(1, [input], Marshal.SizeOf<MenuSmokeInput>()) != 1) throw new InvalidOperationException("Native input injection failed.");
    }

    [StructLayout(LayoutKind.Sequential)] private struct MenuSmokePoint { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] private struct MenuSmokeInput { public uint Type; public MenuSmokeInputData Data; }
    [StructLayout(LayoutKind.Explicit)] private struct MenuSmokeInputData
    {
        [FieldOffset(0)] public MenuSmokeMouse Mouse;
        [FieldOffset(0)] public MenuSmokeKey Key;
    }
    [StructLayout(LayoutKind.Sequential)] private struct MenuSmokeMouse { public int X, Y; public uint Data, Flags, Time; public nuint Extra; }
    [StructLayout(LayoutKind.Sequential)] private struct MenuSmokeKey { public ushort VirtualKey, Scan; public uint Flags, Time; public nuint Extra; }
    [DllImport("user32.dll", EntryPoint = "SendInput", SetLastError = true)] private static extern uint MenuSmokeSendInput(uint count, MenuSmokeInput[] inputs, int size);
    [DllImport("user32.dll", EntryPoint = "ClientToScreen")] private static extern bool MenuSmokeClientToScreen(nint window, ref MenuSmokePoint point);
    [DllImport("user32.dll", EntryPoint = "SetCursorPos")] private static extern bool MenuSmokeSetCursorPos(int x, int y);
    [DllImport("user32.dll", EntryPoint = "SetForegroundWindow")] private static extern bool MenuSmokeSetForegroundWindow(nint window);
    [DllImport("user32.dll", EntryPoint = "GetForegroundWindow")] private static extern nint MenuSmokeGetForegroundWindow();
}

internal static class ContextMenusSmokePages
{
    /// <summary>A page's quarter-turn in degrees clockwise.</summary>
    public static double Turn(this PageDimensions page) => PagePlacement.Of(page, 1).Degrees;
}
