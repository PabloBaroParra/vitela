using System.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;
using Windows.Storage;
using Windows.Storage.Pickers;
using WinRT.Interop;

namespace Pdf.Windows;

/// <summary>Exports a review summary of the comments (GTK #913) as Markdown or CSV.</summary>
public sealed partial class MainWindow
{
    private readonly DropDownButton _exportComments = new();

    private DropDownButton BuildCommentExport()
    {
        ToolbarIcon(_exportComments, ShellIcon.Save, I18n.T("comments-export"));
        var menu = new MenuFlyout();
        foreach (var (label, extension) in new[] { ("comments-export-markdown", ".md"), ("comments-export-csv", ".csv") })
        {
            var item = new MenuFlyoutItem { Text = I18n.T(label) };
            item.Click += async (_, _) => await ExportCommentsAsync(extension);
            menu.Items.Add(item);
        }
        var flatten = new MenuFlyoutItem { Text = I18n.T("comments-flatten") };
        flatten.Click += async (_, _) => await FlattenAnnotationsAsync();
        menu.Items.Add(new MenuFlyoutSeparator());
        menu.Items.Add(flatten);
        _exportComments.Flyout = menu;
        return _exportComments;
    }

    private bool CanExportComments => _session is not null && !_isBusy && !_organizing && !_dialogOpen;

    private void UpdateCommentExport()
    {
        _exportComments.Visibility = _commentCards.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        _exportComments.IsEnabled = CanExportComments;
    }

    private async Task ExportCommentsAsync(string extension)
    {
        if (!CanExportComments || _session is not { } session) return;
        // It carries every comment's text out of the document, as copying one does.
        if (!CanSelectDocumentText()) return;
        if (_commentCards.Count == 0) { AnnotationStatus.Text = I18n.T("comments-export-none"); return; }
        if (await AskCommentSummaryAsync(session.DisplayName) is not { } summary)
        {
            AnnotationStatus.Text = I18n.T("comments-export-cancelled");
            return;
        }
        var name = I18n.T("comments-export-file-name", ("stem", Path.GetFileNameWithoutExtension(session.DisplayName)));
        StorageFile? file = null;
        SetBusy(true);
        try
        {
            var picker = new FileSavePicker
            {
                SuggestedFileName = name,
                DefaultFileExtension = extension,
                CommitButtonText = I18n.T("comments-export-accept"),
            };
            // The format asked for comes first; the other can still be picked.
            foreach (var choice in new[] { ".md", ".csv" }.OrderByDescending(choice => choice == extension))
                picker.FileTypeChoices.Add(I18n.T(choice == ".md" ? "comments-export-filter-markdown" : "comments-export-filter-csv"), [choice]);
            InitializeWithWindow.Initialize(picker, WindowNative.GetWindowHandle(this));
            file = await picker.PickSaveFileAsync();
            AnnotationStatus.Text = file is null ? I18n.T("comments-export-cancelled") : await WriteCommentSummaryAsync(summary, file.Path);
        }
        catch (Exception error)
        {
            AnnotationStatus.Text = I18n.T("comments-export-failed", ("file", file?.Name ?? name), ("error", error.Message));
        }
        finally
        {
            SetBusy(false);
            RestoreAnnotationControls();
        }
    }

    /// <summary>All the comments, or the choice of only the shown ones when the search or filter hides some; null when canceled.</summary>
    private async Task<CommentSummary?> AskCommentSummaryAsync(string document)
    {
        List<CommentThread> all = [.. _commentCards.Select(card => card.Thread)];
        List<CommentThread> shown = [.. _commentCards.Where(card => card.Card.Visibility == Visibility.Visible).Select(card => card.Thread)];
        if (shown.Count == all.Count) return new(document, all, all.Count);
        var dialog = new ContentDialog
        {
            XamlRoot = PageScroller.XamlRoot,
            Title = I18n.T("comments-export-scope-title"),
            Content = new TextBlock { Text = I18n.T("comments-export-scope-detail", ("shown", shown.Count), ("count", all.Count)), TextWrapping = TextWrapping.Wrap },
            PrimaryButtonText = I18n.T("comments-export-scope-shown", ("shown", shown.Count)),
            IsPrimaryButtonEnabled = shown.Count > 0,
            SecondaryButtonText = I18n.T("comments-export-scope-all", ("count", all.Count)),
            CloseButtonText = I18n.T("comments-cancel"),
            DefaultButton = shown.Count > 0 ? ContentDialogButton.Primary : ContentDialogButton.Secondary,
        };
        var answer = await ShowModalAsync(dialog);
        RestoreAnnotationControls();
        return answer switch
        {
            ContentDialogResult.Primary => new(document, shown, all.Count),
            ContentDialogResult.Secondary => new(document, all, all.Count),
            _ => null,
        };
    }

    /// <summary>Writes the format the file's extension names, and answers what to say. A write that fails leaves the file that was there.</summary>
    private static async Task<string> WriteCommentSummaryAsync(CommentSummary summary, string path)
    {
        var text = Path.GetExtension(path).Equals(".csv", StringComparison.OrdinalIgnoreCase) ? summary.Csv() : summary.Markdown();
        var temporary = Path.Combine(Path.GetDirectoryName(path)!, $".{Path.GetFileName(path)}.{Guid.NewGuid():N}.tmp");
        try
        {
            await File.WriteAllTextAsync(temporary, text, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
            File.Move(temporary, path, overwrite: true);
        }
        catch
        {
            // What went wrong with the summary is what to report, not the clean-up.
            try { File.Delete(temporary); } catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
            throw;
        }
        return I18n.T("comments-export-did", ("count", summary.Threads.Count), ("file", Path.GetFileName(path)));
    }
}
