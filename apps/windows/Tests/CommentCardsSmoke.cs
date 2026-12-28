using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;

namespace Pdf.Windows;

/// <summary>
/// Opt-in harness for the comment cards (GTK #877 to #883). It invokes them
/// through UI Automation, so it injects no input, never takes the focus from
/// another window and leaves the clipboard alone. Set VITELA_SMOKE_OUTPUT to
/// an existing directory for its log.
/// </summary>
public partial class App : Application
{
    private MainWindow? _window;
    public App() => BundledPdfium.PointCoreAtBundledLibrary();
    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var output = Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")
            ?? throw new InvalidOperationException("Set VITELA_SMOKE_OUTPUT to an existing directory.");
        var log = System.IO.Path.Combine(output, "comment-cards-smoke.log");
        File.WriteAllText(log, "");
        UnhandledException += (_, error) => File.AppendAllText(log, "\nUNHANDLED " + error.Exception);
        _window = new MainWindow();
        _window.AppWindow.Show(activateWindow: false);
        try
        {
            await _window.CommentCardsSmokeAsync();
            File.AppendAllText(log, "PASS a card resolves, reopens, answers, retypes, locks, unlocks and deletes its thread; a locked thread offers only its unlocking; searching and filtering hide the other cards and survive an edit but not another document; a page heading goes to its page; deleting the shown comments asks, keeps the locked one and is one step; exporting asks which comments and writes them; a flattened copy is written beside the document; annotations hide and come back when one is read, selected or about to be drawn; a comment the file carried leaves the page when deleted and undo brings it back.");
        }
        catch (Exception error) { File.AppendAllText(log, "FAIL " + error); }
        finally { _window.CloseAfterCommentCardsSmoke(); }
    }
}

public sealed partial class MainWindow
{
    internal void CloseAfterCommentCardsSmoke()
    {
        _approvedClose = true;
        if (!_windowClosed) Close();
    }

    internal async Task CommentCardsSmokeAsync()
    {
        static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
        async Task Wait(Func<bool> predicate, string message)
        {
            for (var i = 0; i < 200 && !predicate(); i++) await Task.Delay(25);
            Check(predicate(), message);
        }
        async Task Open(string name, byte[] bytes)
        {
            await OpenDocumentAsync(name, bytes);
            await Wait(() => _slots.Count > 0 && _annotationState?.EditingAllowed == true && !_isBusy, name + " did not open for editing");
            SelectToolPage("Annotate");
        }
        CommentThread Thread() => _annotationState!.Comments.Single();
        StackPanel Card() => _commentsList.Children.OfType<StackPanel>().Single(card => Equals(card.Tag, Thread()));
        StackPanel Actions() => Card().Children.OfType<StackPanel>().Last();
        List<Button> Buttons() => [.. Actions().Children.OfType<Button>()];
        void Press(Button button) => new ButtonAutomationPeer(button).Invoke();
        async Task Menu(string label)
        {
            var more = Actions().Children.OfType<DropDownButton>().Single();
            Check(more.IsEnabled, "The menu is disabled");
            var menu = (MenuFlyout)more.Flyout;
            menu.ShowAt(more);
            await Wait(() => menu.IsOpen, "The menu did not open");
            var item = menu.Items.OfType<MenuFlyoutItem>().Single(item => item.Text == I18n.T(label));
            Check(item.IsEnabled, label + " is disabled");
            new MenuFlyoutItemAutomationPeer(item).Invoke();
            await Task.Delay(300); // A closing flyout does not reopen.
        }
        async Task<ContentDialog> Dialog()
        {
            ContentDialog? dialog = null;
            await Wait(() => (dialog = VisualTreeHelper.GetOpenPopupsForXamlRoot(Content.XamlRoot).Select(popup => popup.Child).OfType<ContentDialog>().FirstOrDefault()) is not null, "No dialog opened");
            return dialog!;
        }
        async Task Answer(string was, string text)
        {
            var dialog = await Dialog();
            var box = (TextBox)dialog.Content;
            Check(box.Text == was, $"The dialog opens with {box.Text}");
            box.Text = text;
            await Wait(() => dialog.IsPrimaryButtonEnabled, "The text cannot be confirmed");
            await Confirm(dialog);
        }
        async Task Confirm(ContentDialog dialog)
        {
            Button? Find(DependencyObject at)
            {
                if (at is Button { Name: "PrimaryButton" } found) return found;
                for (var i = 0; i < VisualTreeHelper.GetChildrenCount(at); i++) if (Find(VisualTreeHelper.GetChild(at, i)) is { } inner) return inner;
                return null;
            }
            Press(Find(dialog)!);
            await Wait(() => !_dialogOpen && !_isBusy, "The dialog did not close");
        }

        await Wait(() => _shellInitialized && Content.XamlRoot is not null, "Shell not loaded");
        await Open(SampleDisplayName, await File.ReadAllBytesAsync(SamplePath));
        await ApplyEditAsync(new PdfCoreEdit.Add(PdfCoreAnnotationKind.TextNote, 0, new(60, 500, 40, 40), new(200, 30, 30), [], "question"));
        RestoreAnnotationControls();

        Press(Buttons()[0]);
        await Wait(() => !_isBusy && Thread().Resolved, "The thread was not resolved");
        Check(AnnotationStatus.Text == I18n.T("comments-did-resolve") && Buttons()[0].Content.Equals(I18n.T("comments-reopen")), "The card does not offer to reopen");
        Press(Buttons()[0]);
        await Wait(() => !_isBusy && !Thread().Resolved, "The thread was not reopened");
        Press(Buttons()[1]);
        await Answer("", "answer");
        await Wait(() => Thread().Replies.Count == 1 && Thread().Replies[0].Contents == "answer", "The reply was not added");
        Press(Buttons()[1]);
        var canceled = await Dialog();
        UpdateAnnotationControls(_annotationState);
        Check(!Buttons()[0].IsEnabled, "The cards stay live behind a dialog");
        canceled.Hide();
        await Wait(() => !_dialogOpen && Buttons()[0].IsEnabled, "Canceling left the cards off");
        Check(Thread().Replies.Count == 1, "Canceling added a reply");
        await Menu("comments-edit");
        await Answer("question", "better question");
        await Wait(() => Thread().Root.Contents == "better question", "The text was not changed");
        await ApplyEditAsync(new PdfCoreEdit.Add(PdfCoreAnnotationKind.TextNote, 0, new(200, 500, 40, 40), new(200, 30, 30), [], "Revisión"));
        RestoreAnnotationControls();
        bool[] Shown() => [.. _commentCards.Select(card => card.Card.Visibility == Visibility.Visible)];
        async Task Search(string query, bool first, bool second, string status)
        {
            _commentSearch.Text = query;
            await Wait(() => Shown().SequenceEqual([first, second]) && _commentSearchStatus.Text == status, $"Searching \"{query}\" shows {string.Join(", ", Shown())} and says {_commentSearchStatus.Text}");
            Check(_commentCards[0].Heading.Visibility == (first || second ? Visibility.Visible : Visibility.Collapsed), "The page heading does not follow its cards");
        }
        Check(_commentSearch.Visibility == Visibility.Visible, "There is no search over the comments");
        await Search("revision", false, true, "1 of 2");
        await Search("answer", true, false, "1 of 2");
        await Search("nowhere", false, false, I18n.T("comments-search-empty"));
        _commentSearch.Text = "";
        await ApplyEditAsync(new PdfCoreEdit.Add(PdfCoreAnnotationKind.TextNote, 1, new(60, 300, 40, 40), new(200, 30, 30), [], "elsewhere"));
        RestoreAnnotationControls();
        async Task Pick(string label)
        {
            _commentFilterButton.Flyout.ShowAt(_commentFilterButton);
            await Wait(() => _commentFilterChoices.IsLoaded && _commentFilterChoices.ActualHeight > 0, "The filter did not open");
            var choices = _commentFilterChoices.Children.OfType<CheckBox>().ToList();
            Check(choices.Select(FacetName).SequenceEqual(["No author", "Page 1", "Page 2", "Note"]), "The filter offers " + string.Join(", ", choices.Select(FacetName)));
            new CheckBoxAutomationPeer(choices.Single(box => FacetName(box) == label)).Toggle();
            _commentFilterButton.Flyout.Hide();
            await Task.Delay(300);
        }
        static string FacetName(CheckBox box) => FacetLabel((Viewer.CommentFacet)box.Tag);
        await Pick("Page 2");
        Check(Shown().SequenceEqual([false, false, true]) && _commentFilterButton.Content.Equals("Filter (1)") && _commentSearchStatus.Text == "1 of 3", "The page is not filtered");
        await ApplyHistoryAndMetadataAsync(true);
        Check(Shown().SequenceEqual([true, true]) && _commentFilters.Count == 0, "The filter waits on a page no comment is on");
        _commentFilterButton.Flyout.ShowAt(_commentFilterButton);
        await Wait(() => _commentFilterButton.Flyout.IsOpen, "The filter did not open again");
        int Offered() => _commentFilterChoices.Children.OfType<CheckBox>().Count();
        Check(Offered() == 3, "The filter offers a page no comment is on");
        await ApplyHistoryAndMetadataAsync(false);
        Check(Offered() == 4, "The open filter does not follow the comments");
        _commentFilterButton.Flyout.Hide();
        await Task.Delay(300);
        await Pick("Note");
        await ApplyHistoryAndMetadataAsync(true);
        Check(Shown().SequenceEqual([true, true]) && _commentFilters.Count == 1, "An edit lost the filter");
        new ButtonAutomationPeer(_clearCommentFilters).Invoke();
        await Wait(() => _commentFilters.Count == 0 && _clearCommentFilters.Visibility == Visibility.Collapsed, "The filter was not cleared");
        await Search("nowhere", false, false, I18n.T("comments-search-empty"));
        await ApplyHistoryAndMetadataAsync(true);
        Check(Shown().SequenceEqual([false]) && _commentSearch.Text == "nowhere", "An edit lost the search");
        _commentSearch.Text = "";
        await Wait(() => Shown().SequenceEqual([true]) && _commentSearchStatus.Visibility == Visibility.Collapsed, "Clearing the search left cards hidden");
        var kept = Thread();
        for (var i = 0; i < 2; i++) await ApplyHistoryAndMetadataAsync(false);
        Check(_commentCards.Count == 3 && _commentCards[0].Heading.Content.Equals("Page 1 · 2 comments"), $"The heading says {_commentCards[0].Heading.Content}");
        Press(_commentCards[2].Heading);
        await Wait(() => _firstVisiblePage == 1, "The heading did not go to its page");
        await ApplyEditAsync(new PdfCoreEdit.SetCommentLocked(kept.Root.AnnotationId!.Value, true));
        RestoreAnnotationControls();
        // The export asks which comments only while some are hidden; its file picker stays out of this.
        Check((await AskCommentSummaryAsync("a.pdf"))!.Threads.Count == 3, "Exporting everything asks first");
        _commentSearch.Text = "elsewhere";
        await Wait(() => Shown().SequenceEqual([false, false, true]), "The search did not narrow the cards");
        var asking = AskCommentSummaryAsync("a.pdf");
        await Confirm(await Dialog());
        var summary = (await asking)!;
        Check(summary.Threads.Single().Root.Contents == "elsewhere" && summary.Total == 3, "The shown comments are not what is exported");
        var file = Path.Combine(Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")!, "summary.csv");
        Check(await WriteCommentSummaryAsync(summary, file) == "Summary of 1 comment saved to summary.csv." && await File.ReadAllTextAsync(file) == summary.Csv()[1..], "The summary was not written");
        Check((await File.ReadAllBytesAsync(file))[..3].SequenceEqual(new byte[] { 0xEF, 0xBB, 0xBF }), "The spreadsheet has no byte order mark, or two");
        var refused = false;
        using (File.Open(file, FileMode.Open, FileAccess.Read, FileShare.Read))
        {
            try { await WriteCommentSummaryAsync(summary with { Document = "b.pdf", Threads = [] }, file); }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException) { refused = true; }
        }
        Check(refused && await File.ReadAllTextAsync(file) == summary.Csv()[1..] && Directory.GetFiles(Path.GetDirectoryName(file)!, "*.tmp").Length == 0, "A failed write lost the summary that was there, or left its own behind");
        _commentSearch.Text = "";
        await Wait(() => Shown().SequenceEqual([true, true, true]), "Clearing the search left cards hidden");
        // The flattened copy replaces the file picked and leaves the session alone.
        var folder = await global::Windows.Storage.StorageFolder.GetFolderFromPathAsync(Environment.GetEnvironmentVariable("VITELA_SMOKE_OUTPUT")!);
        var flat = await folder.CreateFileAsync("flat.pdf", global::Windows.Storage.CreationCollisionOption.ReplaceExisting);
        await WriteFlattenedCopyAsync(_session!.SessionId, flat);
        Check(AnnotationStatus.Text == $"Flattened 3 annotations into {Path.Combine(folder.Path, "flat.pdf")}.", AnnotationStatus.Text);
        Check((await File.ReadAllBytesAsync(Path.Combine(folder.Path, "flat.pdf")))[..4].SequenceEqual("%PDF"u8.ToArray()), "The copy is not a PDF");
        Check(Directory.GetFiles(folder.Path, ".flat*").Length == 0 && Shown().Length == 3, "The copy left something behind or changed the document");
        Press(_deleteShownComments);
        var asks = await Dialog();
        Check(asks.Title.Equals("Delete 2 comments?") && ((TextBlock)asks.Content).Text.EndsWith("1 comment that cannot be deleted will be kept.", StringComparison.Ordinal), $"It asks {asks.Title}");
        await Confirm(asks);
        Check(Thread().Locked && AnnotationStatus.Text == "2 comments deleted. 1 locked comment was not deleted.", $"Deleting says {AnnotationStatus.Text}");
        Press(_deleteShownComments);
        Check(AnnotationStatus.Text.StartsWith(I18n.T("comments-bulk-none"), StringComparison.Ordinal) && !_dialogOpen, "It asks with nothing to delete");
        await ApplyHistoryAndMetadataAsync(true);
        Check(_commentCards.Count == 3, "Deleting several took more than one step");
        for (var i = 0; i < 3; i++) await ApplyHistoryAndMetadataAsync(true);
        await Menu("comments-lock");
        await Wait(() => !_isBusy && Thread().Locked, "The thread was not locked");
        Check(Buttons().Where(button => button is not DropDownButton).All(button => !button.IsEnabled), "A locked thread can still be changed");
        var entries = ((MenuFlyout)Actions().Children.OfType<DropDownButton>().Single().Flyout).Items.OfType<MenuFlyoutItem>().Where(item => item.IsEnabled).Select(item => item.Text);
        Check(entries.SequenceEqual([I18n.T("comments-copy"), I18n.T("comments-unlock")]), "A locked thread offers " + string.Join(", ", entries));
        // The annotation's own menu offers the same, and runs the same steps.
        Viewer.ContextMenuEntry[] OnCanvas(ulong id)
        {
            _selectedAnnotationId = id;
            UpdateAnnotationControls(_annotationState);
            return [.. AnnotationMenuSections().SelectMany(section => section)];
        }
        string MenuOffers(ulong id) => string.Join(", ", OnCanvas(id).Where(entry => entry.Enabled).Select(entry => entry.Label));
        var noted = Thread().Root.AnnotationId!.Value;
        Check(MenuOffers(noted) == "Unlock", $"The menu of a locked comment offers {MenuOffers(noted)}");
        OnCanvas(noted).Single(entry => entry.Label == "Unlock").Run();
        await Wait(() => !_isBusy && !Thread().Locked, "The menu did not unlock the comment");
        Check(MenuOffers(noted) == "Edit, Reply, Duplicate, Bring forward, Send backward, Bring to front, Send to back, Lock, Delete", $"The menu of a comment offers {MenuOffers(noted)}");
        foreach (var (label, text) in new[] { ("Edit", Thread().Root.Contents), ("Reply", "") })
        {
            OnCanvas(noted).Single(entry => entry.Label == label).Run();
            var asked = await Dialog();
            Check(((TextBox)asked.Content).Text == text, label + " opens on another text");
            asked.Hide();
            await Wait(() => !_dialogOpen && !_isBusy, label + " did not close");
        }
        await ApplyHistoryAndMetadataAsync(true);
        Check(Thread().Locked, "Unlocking from the menu is not one step");
        await Menu("comments-unlock");
        await Wait(() => !_isBusy && !Thread().Locked, "The thread was not unlocked");
        var saved = await _facade.ShareBytesAsync(_session!.SessionId);
        Check(saved.IsSuccess, "The document was not written");
        await Menu("comments-delete-thread");
        await Wait(() => !_isBusy && _annotationState!.Comments.Count == 0 && _annotationState.Annotations.Count == 0, "The note was not deleted");
        Check(_commentSearch.Visibility == Visibility.Collapsed, "The search stays with no comments");

        // Each action was one step, and nothing is left to ask about on opening.
        var steps = 0;
        for (; _annotationState!.CanUndo && steps < 20; steps++) await ApplyHistoryAndMetadataAsync(true);
        Check(steps == 8, $"{steps} undo steps for eight edits");

        // The same thread, now the file's: the page paints it.
        _commentSearch.Text = "nothing";
        _commentFilters.Add(new(Viewer.CommentFacetGroup.Kind, Viewer.CommentKind.Note));
        await Open("Saved thread", saved.Value!);
        Check(_commentSearch.Text.Length == 0 && _commentFilters.Count == 0, "The search followed to another document");
        Check(Thread().Replies.Count == 1 && _annotationState!.Annotations.Count == 0, "The saved thread did not come back");
        async Task<byte[]> Page()
        {
            var page = await _facade.RenderThumbnailAsync(_session!.SessionId, 0, 72);
            Check(page.IsSuccess, "The page did not render");
            return page.Value!.Rgba;
        }
        // Hidden, the page's own picture loses the comment the file carries.
        async Task<byte[]> OnScreen(string message)
        {
            await Wait(() => !_slots[0].Render.NeedsRender && !_slots[0].Render.Requested && _slots[0].Image.Source is not null, message);
            return System.Runtime.InteropServices.WindowsRuntime.WindowsRuntimeBufferExtensions.ToArray(((Microsoft.UI.Xaml.Media.Imaging.WriteableBitmap)_slots[0].Image.Source).PixelBuffer);
        }
        var marked = await OnScreen("The page was not drawn");
        Check(ToggleAnnotationsShown() && _annotationsHidden && !_showAnnotationsItem.IsChecked, "The annotations were not hidden");
        Check(!marked.SequenceEqual(await OnScreen("The page was not drawn again")), "The page still shows its annotations");
        var reading = ReadCommentAsync(Thread().Root);
        (await Dialog()).Hide();
        await reading;
        Check(!_annotationsHidden && _showAnnotationsItem.IsChecked, "Reading a comment left the annotations hidden");
        Check(marked.SequenceEqual(await OnScreen("The page was not drawn back")), "The annotations did not come back");
        await ApplyEditAsync(new PdfCoreEdit.Add(PdfCoreAnnotationKind.Highlight, 0, new(60, 300, 100, 40), new(200, 30, 30)));
        var drawn = _annotationState!.Annotations.Single();
        Check(HitTest(0, new(100, 320)) == drawn && _slots[0].Annotations.Children.Count > 0, "The new annotation is not drawn");
        Check(MenuOffers(drawn.Id) == "Recolor, Duplicate, Bring forward, Send backward, Bring to front, Send to back, Delete", $"The menu of a plain highlight offers {MenuOffers(drawn.Id)}");
        ToggleAnnotationsShown();
        Check(HitTest(0, new(100, 320)) is null && _slots[0].Annotations.Children.Count == 0, "A hidden annotation can still be picked");
        NavigateAnnotation(forward: true);
        Check(!_annotationsHidden && _selectedAnnotationId == drawn.Id && _slots[0].Annotations.Children.Count > 0, "Selecting an annotation left it hidden");
        ToggleAnnotationsShown();
        Check(_selectedAnnotationId is null, "A hidden annotation stays selected");
        Arm(AnnotationKind.Ink);
        Check(!_annotationsHidden, "Arming a tool left the annotations hidden");
        Arm(null);
        await ApplyHistoryAndMetadataAsync(true);

        var with = await Page();
        Press(_deleteShownComments);
        await Confirm(await Dialog());
        await Wait(() => !_isBusy && _annotationState!.Comments.Count == 0, "The file's thread was not deleted");
        Check(!with.SequenceEqual(await Page()), "The page still shows the deleted comment");
        await ApplyHistoryAndMetadataAsync(true);
        await Wait(() => _annotationState!.Comments.Count == 1, "Undo did not bring the thread back");
        Check(with.SequenceEqual(await Page()), "Undo left the page without the comment");
    }
}
