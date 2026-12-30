using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>Groups of page items (GTK #940): the facade's calls, and the rules for picking and refusing.</summary>
internal static class ContentGroupTests
{
    private static readonly PdfCoreContentTextRun Name = new(0, 0, new PdfCoreRect(310, 650, 40, 12), "F1", PdfCoreFontKind.Standard14, "Cliente");
    private static readonly PdfCoreContentTextRun Footer = new(1, 0, new PdfCoreRect(300, 40, 30, 10), "F1", PdfCoreFontKind.Standard14, "Pag 1");
    private static readonly PdfCoreContentImage Logo = new(5, 0, new PdfCoreRect(100, 620, 60, 40), "Im1");
    // An id of each kind can be the same number.
    private static readonly PdfCoreContentPath Frame = new(1, 0, new PdfCoreRect(300, 600, 200, 80), PdfCorePathPaint.Stroke);
    private static readonly PdfCoreContentPath Rule = new(4, 0, new PdfCoreRect(50, 500, 500, 0), PdfCorePathPaint.Stroke);

    public static async Task RunAsync()
    {
        var core = new FakeCore { PageTextRuns = [Name, Footer], PageImages = [Logo], PagePaths = [Frame, Rule] };
        var diagnostics = new RecordingLogger();
        using var facade = new PdfDocumentFacade(core, diagnostics);
        var session = (await facade.OpenAsync(new DocumentSource("quote.pdf", [1]))).Value!.SessionId;
        var content = (await facade.PageContentAsync(session, 0)).Value!;
        Check(content.Groups.Count == 0, "a page starts with none");

        var none = ContentSelection.Empty(0);
        var (name, footer, logo) = (none.Toggle(content.TextBlocks[0]), none.Toggle(content.TextBlocks[1]), none.Toggle(content.Images[0]));
        var (frame, rule) = (none.Toggle(content.Paths[0]), none.Toggle(content.Paths[1]));
        var table = name.With(frame);

        // The core's answer becomes the page's groups; nothing else about the document changes.
        core.PageGroups = [new([Name.Id], [], [Frame.Id])];
        var grouped = await facade.GroupContentSelectionAsync(session, content, table, together: true);
        Check(core.GroupEdits.Single() is { Together: true, Images.Count: 0 } sent && sent.Runs.SequenceEqual([Name]) && sent.Paths.SequenceEqual([Frame]), "every item goes as the page has it");
        Check(grouped.IsSuccess && ReferenceEquals(grouped.Value!.TextBlocks, content.TextBlocks), "the page is the one read before");
        var groups = grouped.Value!.Groups;
        Check(groups.Single().Count == 2 && groups[0].Contains(table), "with its group");
        Check(core.RefreshPreviewCalls == 0 && !(await facade.AnnotationStateAsync(session)).Value!.CanUndo, "a group is no edit");
        Check((await facade.PageContentAsync(session, 0)).Value!.Groups.Single().Contains(table), "a later read has it too");

        // One item takes the rest; what is in no group stays alone.
        Check(ContentGroups.Whole(frame.With(logo), groups) is { Count: 3 } whole && whole.Contains(name), "the whole group and the logo");
        Check(ContentGroups.GroupOf(name, groups)?.Contains(frame) == true, "the text's group");
        Check(ContentGroups.GroupOf(footer, groups) is null, "the footer has the frame's id and is no member");
        var both = ContentGroups.Toggled(logo, frame, groups);
        Check(both.Count == 3, "a SHIFT press takes the whole group in");
        Check(ContentGroups.Toggled(both, name, groups) is { Count: 1, LoneImage: not null }, "and out");
        Check(ContentGroups.Toggled(name, frame, groups).IsEmpty, "a group held in part counts as held");

        Check(ContentGroups.RefusalKey(GroupAct.Group, logo, groups) == "group-needs-items", "one item is no group");
        Check(ContentGroups.RefusalKey(GroupAct.Group, table, groups) == "group-already", "one group already");
        Check(ContentGroups.RefusalKey(GroupAct.Group, table.With(rule), groups) is null, "a group takes another item in");
        Check(ContentGroups.RefusalKey(GroupAct.Group, logo.With(rule), groups) is null, "two loose items");
        Check(ContentGroups.RefusalKey(GroupAct.Ungroup, logo.With(rule), groups) == "group-nothing-grouped", "nothing to let go of");
        Check(ContentGroups.RefusalKey(GroupAct.Ungroup, both, groups) is null, "a group among other items");
        Check(ContentGroups.Shortcut(GroupAct.Group).Label == "Ctrl+Alt+G" && ContentGroups.Shortcut(GroupAct.Ungroup).Label == "Ctrl+Alt+Shift+G", "the keys");

        core.PageGroups = [];
        var released = await facade.GroupContentSelectionAsync(session, grouped.Value, table, together: false);
        Check(!core.GroupEdits[^1].Together && released.Value!.Groups.Count == 0, "ungrouped");

        core.ContentSelectionRefusal = "The page has changed since the selection was made.";
        var refused = await facade.GroupContentSelectionAsync(session, content, table, together: true);
        Check(!refused.IsSuccess && refused.Error!.Message == core.ContentSelectionRefusal, "a refusal is the core's sentence");
        core.ContentSelectionRefusal = null;
        var edits = core.GroupEdits.Count;
        var gone = await facade.GroupContentSelectionAsync("gone", content, table, together: true);
        Check(gone.Error?.Message == Pdf.Windows.Localization.I18n.T("error-document-unavailable") && diagnostics.Categories[^1] == PdfCoreError.DocumentNotFound
            && core.GroupEdits.Count == edits, "a closed document has no groups");
    }

    private static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
}

internal sealed partial class FakeCore
{
    public IReadOnlyList<PdfCoreContentGroup> PageGroups { get; set; } = [];
    public List<PdfCoreContentSelectionEdit.Group> GroupEdits { get; } = [];
    public List<(IPdfCoreDocument From, IPdfCoreDocument To)> CarriedItems { get; } = [];

    public void GroupContentSelection(IPdfCoreDocument document, PdfCoreContentSelectionEdit.Group edit)
    {
        if (ContentSelectionRefusal is { } refusal) throw new PdfCoreException(PdfCoreError.UnsupportedOperation, "UnsupportedOperation", refusal);
        GroupEdits.Add(edit);
    }

    public IReadOnlyList<PdfCoreContentGroup> ReadPageGroups(IPdfCoreDocument document, uint pageIndex) => PageGroups;

    public void CarryTrackedItems(IPdfCoreDocument from, IPdfCoreDocument to) => CarriedItems.Add((from, to));
}
