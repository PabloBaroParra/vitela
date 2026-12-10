using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// Opt-in native-input harness for the saved-signature offer: which button
/// has the keyboard focus when it opens, and what a real Enter answers. It
/// opens the offer directly with an in-memory picture, so the signature
/// remembered on this PC is never read, replaced or deleted. Enter is injected
/// with SendInput; run it on an interactive desktop left alone until it exits.
/// Set VITELA_SMOKE_OUTPUT to an existing directory for its log.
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
            await _window.SavedSignatureFocusSmokeAsync();
            File.WriteAllText(Path.Combine(output, "saved-signature-focus-smoke.log"),
                "PASS offer with a picture opens focused on Use (not Delete) and an injected Enter answers Use; " +
                "offer with an undecodable picture opens focused on Draw new (Use disabled) and an injected Enter answers Draw new; Enter never answers Delete.");
        }
        catch (Exception error) { File.WriteAllText(Path.Combine(output, "saved-signature-focus-smoke.log"), "FAIL " + error); }
        finally { _window.Close(); }
    }
}

public sealed partial class MainWindow
{
    internal async Task SavedSignatureFocusSmokeAsync()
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
            ? VisualTreeHelper.GetOpenPopupsForXamlRoot(root).SelectMany(p => Descendants(p.Child)).OfType<ContentDialog>().FirstOrDefault() : null;
        string? FocusedName() => (FocusManager.GetFocusedElement(Content.XamlRoot) as FrameworkElement)?.Name;
        string? FocusedAutomationId() => FocusManager.GetFocusedElement(Content.XamlRoot) is DependencyObject element
            ? Microsoft.UI.Xaml.Automation.AutomationProperties.GetAutomationId(element) : null;

        async Task Offer(byte[] png, string focused, SavedSignatureChoice expected, string what)
        {
            var asking = AskSavedSignatureAsync(png);
            await Wait(() => CurrentDialog() is not null, what + ": the offer did not open");
            await Wait(() => FocusedName() == focused, $"{what}: focus is on '{FocusedName()}' ({FocusedAutomationId()}, {FocusManager.GetFocusedElement(Content.XamlRoot)?.GetType().Name}, foreground {SavedSignatureGetForegroundWindow() == WinRT.Interop.WindowNative.GetWindowHandle(this)}), not {focused}");
            Check(FocusedAutomationId() != "DeleteSavedSignature", what + ": Delete must not have the focus");
            await Task.Delay(200);
            Check(FocusedName() == focused, what + ": the focus moved off " + focused + " after opening");
            await SavedSignatureSetForegroundAsync();
            SavedSignatureEnter();
            await Wait(() => asking.IsCompleted, what + ": Enter did not close the offer");
            var choice = await asking;
            Check(choice != SavedSignatureChoice.Delete, what + ": Enter deleted the saved signature");
            Check(choice == expected, $"{what}: Enter answered {choice}, not {expected}");
            await Wait(() => CurrentDialog() is null, what + ": the offer stayed open");
        }

        await Wait(() => Content.XamlRoot is not null, "Window not loaded");
        await SavedSignatureSetForegroundAsync();
        List<List<PadPoint>> strokes = [[new(10, 10), new(210, 10)], [new(10, 40), new(110, 50)]];
        var png = SignaturePng.Render(strokes, SignaturePadView.StrokeWidth) ?? throw new InvalidOperationException("No PNG for a drawn signature.");
        await Offer(png, "PrimaryButton", SavedSignatureChoice.Use, "With a picture");
        await Offer([1, 2, 3], "SecondaryButton", SavedSignatureChoice.DrawNew, "Without a picture");
    }

    /// <summary>Raises the window, retrying while it is still being activated after launch.</summary>
    private async Task SavedSignatureSetForegroundAsync()
    {
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(this);
        for (var attempt = 0; attempt < 100 && SavedSignatureGetForegroundWindow() != handle; attempt++)
        {
            SavedSignatureSetForegroundWindow(handle);
            await Task.Delay(50);
        }
        if (SavedSignatureGetForegroundWindow() != handle)
            throw new InvalidOperationException("The smoke window is not in the foreground; native keyboard input would go elsewhere.");
    }

    private static void SavedSignatureEnter()
    {
        foreach (var flags in new[] { 0u, 0x0002u })
        {
            var input = new SavedSignatureInput { Type = 1, Data = new SavedSignatureInputData { Key = new SavedSignatureKey { VirtualKey = 0x0D, Flags = flags } } };
            if (SavedSignatureSendInput(1, [input], Marshal.SizeOf<SavedSignatureInput>()) != 1) throw new InvalidOperationException("Native input injection failed.");
        }
    }

    [StructLayout(LayoutKind.Sequential)] private struct SavedSignatureInput { public uint Type; public SavedSignatureInputData Data; }
    [StructLayout(LayoutKind.Explicit)] private struct SavedSignatureInputData
    {
        [FieldOffset(0)] public SavedSignatureMouse Mouse;
        [FieldOffset(0)] public SavedSignatureKey Key;
    }
    [StructLayout(LayoutKind.Sequential)] private struct SavedSignatureMouse { public int X, Y; public uint Data, Flags, Time; public nuint Extra; }
    [StructLayout(LayoutKind.Sequential)] private struct SavedSignatureKey { public ushort VirtualKey, Scan; public uint Flags, Time; public nuint Extra; }
    [DllImport("user32.dll", EntryPoint = "SendInput", SetLastError = true)] private static extern uint SavedSignatureSendInput(uint count, SavedSignatureInput[] inputs, int size);
    [DllImport("user32.dll", EntryPoint = "SetForegroundWindow")] private static extern bool SavedSignatureSetForegroundWindow(nint window);
    [DllImport("user32.dll", EntryPoint = "GetForegroundWindow")] private static extern nint SavedSignatureGetForegroundWindow();
}
