using Microsoft.UI.Xaml;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The status bar's save state (GTK #900): whether the document in front
/// matches its file, said all the time rather than once in a message the next
/// one replaces. It reads the flag the tab's marker and the window title read,
/// so once the strip has redrawn the three agree.
/// </summary>
public sealed partial class MainWindow
{
    /// <summary>A save, sign or protect has started writing the document in front.</summary>
    private bool _writingDocument;

    /// <summary>Says "Saving…" at once: the strip's own redraw waits for the write to end.</summary>
    private void BeginDocumentWrite()
    {
        _writingDocument = true;
        ShowSaveState();
    }

    /// <summary>The write ended, either way. What it left is only known once the strip has asked, so it writes the next state.</summary>
    private void EndDocumentWrite()
    {
        if (!_writingDocument) return;
        _writingDocument = false;
        SyncTabStrip();
    }

    /// <summary>
    /// Something other than a save landed on <paramref name="path"/>: a
    /// compressed copy, extracted pages, a split part, or a protected or signed
    /// copy. Whichever tab holds that file, parked or not, no longer matches it.
    /// </summary>
    private void NoteFileWritten(string? path)
    {
        if (TabPaths.Normalize(path) is not { } written) return;
        foreach (var id in _tabList.Holders(written))
        {
            if (_tabs.TryGetValue(id, out var tab) && tab.Session is { } session) tab.Facade.OwnFileReplaced(session.SessionId);
        }
        SyncTabStrip();
    }

    /// <summary>Writes the state of the document in front, or nothing without one.</summary>
    private void ShowSaveState()
    {
        if (_session is null || ActiveTab is not { } tab)
        {
            SaveStateText.Text = "";
            return;
        }
        var state = SaveStates.Of(hasFile: !string.IsNullOrWhiteSpace(_documentOrigin), tab.Dirty, _writingDocument);
        SaveStateText.Text = I18n.T(state.Key());
        SaveStateText.Style = (Style)Application.Current.Resources[state == SaveState.Unsaved ? "UnsavedStatusTextStyle" : "StatusTextStyle"];
    }
}
