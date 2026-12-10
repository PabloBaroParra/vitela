using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Pdf.Windows.Facade;

namespace Pdf.Windows;

/// <summary>
/// Opt-in native-input harness for moving an Organize page card with
/// Alt+Left / Alt+Right and with its "Move page later" menu entry. Keys are
/// injected with SendInput, so they reach the card through the window's own
/// keyboard path (the grid's PreviewKeyDown, the held-Alt state read from the
/// thread's keyboard). Run it on an interactive desktop without touching the
/// keyboard or mouse until it exits. Set VITELA_SMOKE_OUTPUT to an existing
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
        _window = new MainWindow();
        _window.Activate();
        try
        {
            await _window.OrganizePageKeysSmokeAsync();
            File.WriteAllText(Path.Combine(output, "organize-page-keys-smoke.log"),
                "PASS injected Alt+Right on the focused second card moves its page one later, one Undo restores it, focus stays on the moved card's grid item; " +
                "injected Alt+Left on the first card changes nothing and keeps focus; keyboard-opened card menu, Down to Move page later, Enter moves the page and focus lands on the moved card.");
        }
        catch (Exception error) { File.WriteAllText(Path.Combine(output, "organize-page-keys-smoke.log"), "FAIL " + error); }
        finally { _window.Close(); }
    }
}

public sealed partial class MainWindow
{
    private const ushort OrganizeKeysVkMenu = 0x12, OrganizeKeysVkLeft = 0x25, OrganizeKeysVkRight = 0x27,
        OrganizeKeysVkDown = 0x28, OrganizeKeysVkReturn = 0x0D;

    internal async Task OrganizePageKeysSmokeAsync()
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        async Task Wait(Func<bool> predicate, string message)
        {
            for (var i = 0; i < 200 && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), message);
        }
        async Task Ready()
        {
            await RefreshOrganizePageSourcesAsync(_thumbnailGeneration);
            await Wait(() => OrganizePagesReady, "Pages never became ready");
        }
        object? Focused() => FocusManager.GetFocusedElement(Content.XamlRoot);
        object? ItemOf(Border card) { OrganizeGrid.UpdateLayout(); return OrganizeGrid.ContainerFromItem(card); }
        int BlankAt() => (int)_organizePageSnapshot!.Blocks.Single(block => block.Source == DocumentBlockSource.Blank).Start;
        async Task FocusCard(Border card)
        {
            var item = (Control)ItemOf(card)!;
            item.Focus(FocusState.Keyboard);
            await Wait(() => ReferenceEquals(Focused(), item), "The card's grid item did not take focus");
        }

        await Wait(() => Content.XamlRoot is not null, "Window not loaded");
        await OpenDocumentAsync("Vitela sample.pdf", await File.ReadAllBytesAsync(SamplePath));
        await EnterOrganizeViewAsync();
        ShowOrganizeDocuments(false);
        await Ready();
        var original = _session!.PageCount;
        Check(original >= 2, "The sample needs two pages so the second card can move later");
        // A blank page as card 2 gives the moved page a provenance the core reports back.
        await InsertBlankPageAsync(1, PageOrientation.Portrait);
        await Ready();
        Check(BlankAt() == 1, "The blank page is the second card");
        await OrganizeKeysSetForegroundAsync();

        // Alt+Right on the focused second card.
        var blank = _organizeCards[1];
        await FocusCard(blank);
        var revision = _organizePageSnapshot!.Revision;
        await OrganizeKeysAltChordAsync(OrganizeKeysVkRight);
        await Wait(() => _organizeCards.IndexOf(blank) == 2 && OrganizePagesReady, "Alt+Right did not move the card one later");
        await Ready();
        Check(BlankAt() == 2 && _organizePageSnapshot!.Revision != revision, "Alt+Right must move the page itself one later in the core");
        Check(((OrganizeCard)blank.Tag).Number.Text == "3", "The moved card is renumbered");
        await Wait(() => Focused() == ItemOf(blank), "Focus must follow the moved card");
        await Task.Delay(300);
        Check(Focused() == ItemOf(blank), "Focus must stay on the moved card");
        await RunOrganizeHistoryAsync(true);
        await Ready();
        Check(BlankAt() == 1 && _session!.PageCount == original + 1, "One Undo must restore the order");

        // Alt+Left on the first card: nothing moves, the focus stays.
        var first = _organizeCards[0];
        await FocusCard(first);
        revision = _organizePageSnapshot!.Revision;
        await OrganizeKeysAltChordAsync(OrganizeKeysVkLeft);
        await Task.Delay(400);
        Check(_organizeCards[0] == first && _organizePageSnapshot!.Revision == revision && BlankAt() == 1, "Alt+Left on the first card must be a no-op");
        Check(Focused() == ItemOf(first), "Alt+Left on the first card must keep the focus there");

        // The card menu, by keyboard: Enter on its button, Down to Move page later, Enter.
        blank = _organizeCards[BlankAt()];
        var state = (OrganizeCard)blank.Tag;
        var more = (Button)state.Actions[^1];
        var menu = (MenuFlyout)more.Flyout;
        more.Focus(FocusState.Keyboard);
        await Wait(() => ReferenceEquals(Focused(), more), "The card's menu button did not take focus");
        await OrganizeKeysKeyAsync(OrganizeKeysVkReturn);
        await Wait(() => menu.IsOpen, "Enter did not open the card menu");
        for (var i = 0; i < 4 && state.Next.FocusState == FocusState.Unfocused; i++) await OrganizeKeysKeyAsync(OrganizeKeysVkDown);
        Check(state.Next.FocusState != FocusState.Unfocused, "Down never reached Move page later");
        revision = _organizePageSnapshot!.Revision;
        await OrganizeKeysKeyAsync(OrganizeKeysVkReturn);
        await Wait(() => _organizeCards.IndexOf(blank) == 2 && OrganizePagesReady && !menu.IsOpen, "Move page later did not move the card");
        await Ready();
        Check(BlankAt() == 2 && _organizePageSnapshot!.Revision != revision, "Move page later must move the page in the core");
        await Wait(() => Focused() == ItemOf(blank), "Focus must land on the moved card after the menu closes");
        await Task.Delay(300);
        Check(Focused() == ItemOf(blank), "The closing menu must not take the focus back");

        await RunOrganizeHistoryAsync(true);
        await RunOrganizeHistoryAsync(true);
        await Ready();
        Check(_session!.PageCount == original && _organizePageSnapshot!.Blocks.All(block => block.Source == DocumentBlockSource.Base),
            "Sample must be restored");
    }

    private async Task OrganizeKeysAltChordAsync(ushort key)
    {
        OrganizeKeysSend(OrganizeKeysVkMenu, false);
        OrganizeKeysSend(key, false);
        OrganizeKeysSend(key, true);
        OrganizeKeysSend(OrganizeKeysVkMenu, true);
        await Task.Delay(250);
    }

    private async Task OrganizeKeysKeyAsync(ushort key)
    {
        OrganizeKeysSend(key, false);
        OrganizeKeysSend(key, true);
        await Task.Delay(250);
    }

    /// <summary>Raises the window, retrying while it is still being activated after launch.</summary>
    private async Task OrganizeKeysSetForegroundAsync()
    {
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(this);
        for (var attempt = 0; attempt < 100 && OrganizeKeysGetForegroundWindow() != handle; attempt++)
        {
            OrganizeKeysSetForegroundWindow(handle);
            await Task.Delay(50);
        }
        if (OrganizeKeysGetForegroundWindow() != handle)
            throw new InvalidOperationException("The smoke window is not in the foreground; native keyboard input would go elsewhere.");
    }

    private static void OrganizeKeysSend(ushort key, bool up)
    {
        // The arrows are extended keys; without the flag they read as the keypad's.
        var flags = (key is >= 0x21 and <= 0x2E ? 0x0001u : 0u) | (up ? 0x0002u : 0u);
        var input = new OrganizeKeysInput { Type = 1, Data = new OrganizeKeysInputData { Key = new OrganizeKeysKey { VirtualKey = key, Flags = flags } } };
        if (OrganizeKeysSendInput(1, [input], Marshal.SizeOf<OrganizeKeysInput>()) != 1) throw new InvalidOperationException("Native input injection failed.");
    }

    [StructLayout(LayoutKind.Sequential)] private struct OrganizeKeysInput { public uint Type; public OrganizeKeysInputData Data; }
    [StructLayout(LayoutKind.Explicit)] private struct OrganizeKeysInputData
    {
        [FieldOffset(0)] public OrganizeKeysMouse Mouse;
        [FieldOffset(0)] public OrganizeKeysKey Key;
    }
    [StructLayout(LayoutKind.Sequential)] private struct OrganizeKeysMouse { public int X, Y; public uint Data, Flags, Time; public nuint Extra; }
    [StructLayout(LayoutKind.Sequential)] private struct OrganizeKeysKey { public ushort VirtualKey, Scan; public uint Flags, Time; public nuint Extra; }
    [DllImport("user32.dll", EntryPoint = "SendInput", SetLastError = true)] private static extern uint OrganizeKeysSendInput(uint count, OrganizeKeysInput[] inputs, int size);
    [DllImport("user32.dll", EntryPoint = "SetForegroundWindow")] private static extern bool OrganizeKeysSetForegroundWindow(nint window);
    [DllImport("user32.dll", EntryPoint = "GetForegroundWindow")] private static extern nint OrganizeKeysGetForegroundWindow();
}
