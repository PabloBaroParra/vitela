using Microsoft.UI.Xaml;
using Pdf.Windows.Facade;

namespace Pdf.Windows;

/// <summary>
/// Opt-in harness for the status bar's save state (GTK #900). It injects no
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
        var log = Path.Combine(output, "save-state-smoke.log");
        File.WriteAllText(log, "");
        UnhandledException += (_, error) => File.AppendAllText(log, "\nUNHANDLED " + error.Exception);
        _window = new MainWindow();
        _window.AppWindow.Show(activateWindow: false);
        try
        {
            await _window.SaveStateSmokeAsync(output);
            File.AppendAllText(log, "PASS an unedited file is Saved; an edit marks the bar, the tab and the title; undo clears all three and redo marks them again; a write says Saving… then Saved; Home hides it; a new document is Not saved yet.");
        }
        catch (Exception error) { File.AppendAllText(log, "FAIL " + error); }
        finally { _window.Close(); }
    }
}

public sealed partial class MainWindow
{
    internal async Task SaveStateSmokeAsync(string output)
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        async Task Wait(Func<bool> predicate, string message)
        {
            for (var i = 0; i < 200 && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), $"{message}: bar '{SaveStateText.Text}', title '{Title}'");
        }
        Task Shows(string state, bool marked, string message) => Wait(() => SaveStateText.Text == state
            && SaveStateText.Visibility == Visibility.Visible && ActiveTab?.Dirty == marked && Title.StartsWith('•') == marked, message);

        await Wait(() => Content.XamlRoot is not null, "Window not loaded");
        Check(SaveStateText.Visibility == Visibility.Collapsed, "Home has no document to speak of");
        var path = Path.Combine(output, "save-state-fixture.pdf");
        File.Copy(SamplePath, path, overwrite: true);
        await OpenDocumentAsync("save-state-fixture.pdf", await File.ReadAllBytesAsync(path), path);
        await Shows("Saved", false, "A file just opened");

        await ApplyEditAsync(new PdfCoreEdit.Add(PdfCoreAnnotationKind.Highlight, 0,
            new PdfCoreRect(10, 20, 30, 40), new PdfCoreColor(255, 220, 0)));
        await Shows("Unsaved changes", true, "An edit");
        await ApplyHistoryAsync(true);
        await Shows("Saved", false, "Undone back to the file");
        await ApplyHistoryAsync(false);
        await Shows("Unsaved changes", true, "Redone");

        // A compressed copy over the open file: undoing no longer leads back to it.
        NoteFileWritten(path.ToUpperInvariant());
        await ApplyHistoryAsync(true);
        await Shows("Unsaved changes", true, "Undone after another write to the file");
        await ApplyHistoryAsync(false);

        var file = await global::Windows.Storage.StorageFile.GetFileFromPathAsync(path);
        var writing = WritePickedPdfAsync(_session!.SessionId, file, acknowledged: false);
        Check(SaveStateText.Text == "Saving…", $"A write must say so at once: '{SaveStateText.Text}'");
        Check(await writing, $"The write failed: {AnnotationStatus.Text}");
        await Shows("Saved", false, "Written");

        // The same over a file held by a parked tab nobody edited: a split part can land there.
        var held = ActiveTab!;
        await CreateNewDocumentAsync();
        await Shows("Not saved yet", false, "A new tab in front");
        NoteFileWritten(path);
        await Wait(() => held.Dirty && !ActiveTab!.Dirty, "The parked tab whose file was replaced must be marked, and only it");

        ShowHomeView();
        await Wait(() => SaveStateText.Visibility == Visibility.Collapsed, "Home still shows a save state");
        ShowEditorView();
        await Shows("Not saved yet", false, "Back in the editor");
    }
}
