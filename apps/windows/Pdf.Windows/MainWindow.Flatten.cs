using Pdf.Windows.Localization;
using Windows.Storage;
using Windows.Storage.Pickers;
using WinRT.Interop;

namespace Pdf.Windows;

/// <summary>Saves a copy with the annotations flattened into its pages (GTK #917).</summary>
public sealed partial class MainWindow
{
    private bool _flattening;

    private async Task FlattenAnnotationsAsync()
    {
        if (_flattening || _isBusy || _organizing || _dialogOpen || _session is not { } session) return;
        _flattening = true;
        try
        {
            SetBusy(true);
            // An edit still open in the page is part of the copy.
            if (!await PrepareDocumentLifecycleAsync()) return;
            var refusal = await _facade.FlattenRefusalAsync(session.SessionId);
            if (!refusal.IsSuccess || refusal.Value is not null)
            {
                AnnotationStatus.Text = refusal.Value ?? refusal.Error!.Message;
                return;
            }
            var picker = new FileSavePicker
            {
                SuggestedFileName = I18n.T("flatten-file-name", ("stem", Path.GetFileNameWithoutExtension(session.DisplayName))),
                DefaultFileExtension = ".pdf",
                CommitButtonText = I18n.T("write-accept"),
            };
            picker.FileTypeChoices.Add("PDF", [".pdf"]);
            InitializeWithWindow.Initialize(picker, WindowNative.GetWindowHandle(this));
            var file = await picker.PickSaveFileAsync();
            if (file is null)
            {
                AnnotationStatus.Text = I18n.T("flatten-cancelled");
                return;
            }
            if (_session?.SessionId != session.SessionId || RefuseHeldDestination(file.Path)) return;
            await WriteFlattenedCopyAsync(session.SessionId, file);
        }
        catch (Exception error)
        {
            AnnotationStatus.Text = _facade.SaveWriteFailure(error).Error!.Message;
        }
        finally
        {
            _flattening = false;
            SetBusy(false);
            RestoreAnnotationControls();
        }
    }

    /// <summary>Through a temporary beside it, so a failed write leaves the file that was there.</summary>
    private async Task WriteFlattenedCopyAsync(string sessionId, StorageFile file)
    {
        AnnotationStatus.Text = I18n.T("flatten-busy");
        var copy = await _facade.FlattenedCopyAsync(sessionId);
        if (!copy.IsSuccess)
        {
            AnnotationStatus.Text = copy.Error!.Message;
            return;
        }
        var path = file.Path;
        var folder = await StorageFolder.GetFolderFromPathAsync(Path.GetDirectoryName(path)!);
        var temporary = await folder.CreateFileAsync($".{file.Name}.{Guid.NewGuid():N}.tmp", CreationCollisionOption.GenerateUniqueName);
        try
        {
            await FileIO.WriteBytesAsync(temporary, copy.Value!.Bytes);
            await temporary.MoveAndReplaceAsync(file);
        }
        catch
        {
            try { await temporary.DeleteAsync(); }
            catch { }
            throw;
        }
        NoteFileWritten(path);
        AnnotationStatus.Text = copy.Value.Summary(path);
    }
}
