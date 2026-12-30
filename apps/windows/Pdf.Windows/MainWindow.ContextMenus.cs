using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;
using Point = Windows.Foundation.Point;

namespace Pdf.Windows;

/// <summary>
/// Right-click menus (GTK #735 <c>context_menu.rs</c>). One helper opens
/// every menu the same way: <see cref="UIElement.ContextRequested"/>, which
/// WinUI raises for a right-click, and for the Menu key or Shift+F10 on the
/// element holding the focus. Each entry runs the function the matching
/// button or shortcut already runs, and an entry that is not allowed now is
/// shown disabled, never hidden (<see cref="ContextMenuLayout"/>).
/// </summary>
/// <remarks>
/// This partial holds the helper and the page canvas's menu. The tab strip,
/// the Organize page cards and the Organize block cards wire theirs where
/// they build those elements.
/// </remarks>
public sealed partial class MainWindow
{
    /// <summary>A menu to show: over <see cref="Anchor"/>, at <see cref="At"/> in its coordinates, or over its middle from the keyboard.</summary>
    private readonly record struct ContextMenuRequest(UIElement Anchor, Point? At, IReadOnlyList<IReadOnlyList<ContextMenuEntry>> Sections);

    /// <summary>The menu shown last, so a new one closes it and a UI smoke can find its entries.</summary>
    private MenuFlyout? _contextMenu;

    /// <summary>
    /// Wires <paramref name="target"/>'s menu. <paramref name="request"/> says
    /// what to show for this request, or null to leave it to an ancestor (the
    /// request bubbles on, as an unhandled one does).
    /// </summary>
    private void AttachContextMenu(UIElement target, Func<ContextRequestedEventArgs, ContextMenuRequest?> request)
    {
        target.ContextRequested += (_, args) =>
        {
            // A text box answers with its own menu, and an inner element's
            // menu is the more specific one.
            if (args.Handled || request(args) is not { } menu) return;
            args.Handled = true;
            ShowContextMenu(menu);
        };
    }

    /// <summary>Where a pointer request happened, relative to <paramref name="element"/>; null from the keyboard.</summary>
    private static Point? ContextMenuPointer(ContextRequestedEventArgs args, UIElement element) =>
        args.TryGetPosition(element, out var point) ? point : null;

    private void ShowContextMenu(ContextMenuRequest menu)
    {
        var flyout = new MenuFlyout();
        AddContextMenuRows(flyout.Items, menu.Sections);
        if (flyout.Items.Count == 0) return;
        _contextMenu?.Hide();
        var at = menu.At ?? (menu.Anchor is FrameworkElement element
            ? new Point(element.ActualWidth / 2, element.ActualHeight / 2)
            : new Point(0, 0));
        _contextMenu = flyout;
        flyout.Closed += (_, _) => { if (_contextMenu == flyout) _contextMenu = null; };
        flyout.ShowAt(menu.Anchor, new FlyoutShowOptions { Position = at, ShowMode = FlyoutShowMode.Standard });
    }

    private static void AddContextMenuRows(IList<MenuFlyoutItemBase> items, IReadOnlyList<IReadOnlyList<ContextMenuEntry>> sections)
    {
        foreach (var row in ContextMenuLayout.Rows(sections))
        {
            if (row is null)
            {
                items.Add(new MenuFlyoutSeparator());
                continue;
            }
            if (row.Submenu is { } submenu)
            {
                var parent = new MenuFlyoutSubItem { Text = row.Label, IsEnabled = row.Enabled };
                AddContextMenuRows(parent.Items, submenu);
                items.Add(parent);
                continue;
            }
            var item = new MenuFlyoutItem { Text = row.Label, IsEnabled = row.Enabled };
            if (row.Shortcut is { } keys) item.KeyboardAcceleratorTextOverride = keys;
            if (row.Reason is { } reason) AutomationProperties.SetHelpText(item, reason);
            // A filled circle, the icon font's nearest thing to a swatch.
            if (row.Color is { } color) item.Icon = new FontIcon { Glyph = "\uE91F", Foreground = new Microsoft.UI.Xaml.Media.SolidColorBrush(global::Windows.UI.Color.FromArgb(255, color.R, color.G, color.B)) };
            var run = row.Run;
            item.Click += (_, _) => run();
            items.Add(item);
        }
    }

    /// <summary>An entry that clicks <paramref name="button"/>, disabled exactly when the button is.</summary>
    private static ContextMenuEntry ButtonEntry(string label, ButtonBase button, RoutedEventHandler click, string? shortcut = null) =>
        new(label, button.IsEnabled, () => ClickIfEnabled(button, click), shortcut);

    /// <summary>
    /// A page's menu from the pointer: the annotation under it — selected
    /// first, the selection the toolbar's buttons act on — or the page's own.
    /// A request from the keyboard is left to <see cref="PageScrollerContextMenu"/>.
    /// </summary>
    private void ConnectPageContextMenu(PageSlot slot, int pageIndex)
    {
        AttachContextMenu(slot.Container, args =>
        {
            if (ContextMenuPointer(args, slot.Annotations) is not { } at || !CanvasMenuOpen) return null;
            var point = ToPdf(slot, pageIndex, at);
            SelectGroupAt(slot, (uint)pageIndex, point);
            var hit = AnnotationsArePicked ? HitTest((uint)pageIndex, point) : null;
            if (CanvasMenu.Resolve(pageIndex, hit is not null, AnnotationsArePicked, _firstVisiblePage, _slots.Count) is not { } target) return null;
            if (target.Kind == CanvasMenuKind.Annotation)
            {
                _selectedAnnotationId = hit!.Id;
                UpdateAnnotationControls(_annotationState);
                RedrawAnnotations();
            }
            return new ContextMenuRequest(slot.Annotations, at, CanvasMenuSections(target));
        });
    }

    /// <summary>
    /// The Menu key and Shift+F10 on the focused page view: the selected
    /// annotation's menu when there is one, otherwise that of
    /// <see cref="CanvasMenu.KeyboardPage"/>.
    /// </summary>
    private void ConnectPageScrollerContextMenu() => AttachContextMenu(PageScroller, PageScrollerContextMenu);

    private ContextMenuRequest? PageScrollerContextMenu(ContextRequestedEventArgs args)
    {
        // A pointer request that reached the scroller fell between pages.
        if (ContextMenuPointer(args, PageScroller) is not null || !CanvasMenuOpen) return null;
        if (CanvasMenu.Resolve(null, _selectedAnnotationId is not null, AnnotationsArePicked, CanvasMenu.KeyboardPage(SelectedTextPage(), _firstVisiblePage, _lastVisiblePage), _slots.Count) is not { } target) return null;
        return new ContextMenuRequest(PageScroller, null, CanvasMenuSections(target));
    }

    /// <summary>The canvas has a menu while a document's pages are on screen.</summary>
    private bool CanvasMenuOpen => EditorView.Visibility == Visibility.Visible && _session is not null && !_organizing && _slots.Count > 0;

    /// <summary>Whether a press picks annotations: not while content or forms editing owns the page, and only where they may be edited.</summary>
    private bool AnnotationsArePicked => !_contentEditMode && !_formEditMode && _annotationState?.EditingAllowed == true;

    private IReadOnlyList<IReadOnlyList<ContextMenuEntry>> CanvasMenuSections(CanvasMenuTarget target) =>
        target.Kind == CanvasMenuKind.Annotation ? AnnotationMenuSections() : PageMenuSections(target.PageIndex);

    /// <summary>
    /// The selected annotation's menu (GTK #919): Edit, Recolor and Reply;
    /// Duplicate, the order and the lock; Delete. A comment's entries are its card's.
    /// </summary>
    private IReadOnlyList<IReadOnlyList<ContextMenuEntry>> AnnotationMenuSections()
    {
        var selected = SelectedAnnotation;
        var thread = selected is null ? null : _commentCards.Select(card => card.Thread).FirstOrDefault(thread => thread.Root.AnnotationId == selected.Id);
        var textBox = selected?.Kind == AnnotationKind.FreeText;
        var may = AnnotationMenuEntries.For(CanDuplicateAnnotation, textBox, thread);
        var session = _session?.SessionId ?? "";
        ContextMenuEntry OnThread(string label, bool enabled, Func<CommentThread, ulong, Task> run) => new(I18n.T(label), enabled, async () =>
        {
            if (thread?.Root.AnnotationId is { } id) await run(thread, id);
        });
        ContextMenuEntry Unlocked(ContextMenuEntry entry) => entry with { Enabled = entry.Enabled && may.Change };
        return
        [
            [
                textBox
                    ? Unlocked(ButtonEntry(I18n.T("comments-edit"), EditFreeTextButton, EditFreeTextButton_Click))
                    : OnThread("comments-edit", may.Edit, (on, id) => RetypeCommentAsync(session, on.Root, id)),
                Unlocked(RecolorEntry()),
                OnThread("comments-reply", may.Reply, (on, id) => ReplyToCommentAsync(session, on.Root, id)),
            ],
            [
                new(I18n.T("annotate-menu-duplicate"), may.Change, async () => await DuplicateSelectedAnnotationAsync(), "Ctrl+D"),
                .. AnnotationOrderEntries(may.Change),
                OnThread(thread?.Locked == true ? "comments-unlock" : "comments-lock", may.Lock, (on, id) => SetCommentLockedAsync(session, id, !on.Locked)),
            ],
            [Unlocked(ButtonEntry(I18n.T("annotate-delete"), DeleteAnnotationButton, DeleteAnnotationButton_Click, "Delete"))],
        ];
    }

    /// <summary>Recolor and its submenu (GTK #919): the presets, the other recent colours, and Restyle's dialog.</summary>
    private ContextMenuEntry RecolorEntry()
    {
        var enabled = AnnotationColorButton.IsEnabled;
        ContextMenuEntry Entry(AnnotationColor color) =>
            new(ColorName(color), enabled, async () => await RestyleSelectedAsync(_ => Task.FromResult<AnnotationColor?>(color))) { Color = color };
        return new(I18n.T("annotate-menu-recolor"), enabled, () => { })
        {
            Submenu =
            [
                [.. MarkupColors.Presets.Select(preset => Entry(preset.Color))],
                [.. _markupColors.RecentBeyondPresets.Select(Entry)],
                [ButtonEntry(I18n.T("annotate-menu-other-color"), AnnotationColorButton, AnnotationColorButton_Click)],
            ],
        };
    }

    /// <summary>Page <paramref name="pageIndex"/>'s menu: Copy, Group and Ungroup for selected content, what its selected text offers, its two quarter-turns, Export as images, Organize pages.</summary>
    private IReadOnlyList<IReadOnlyList<ContextMenuEntry>> PageMenuSections(int pageIndex)
    {
        var idle = CanvasIdle;
        var turns = CanvasMenu.CanTurnPage(idle, _session is { PageCount: > 0 }, _session?.ContentEditingAllowed == true);
        return
        [
            [new(I18n.T("page-menu-copy"), idle && CanCopyFromCanvas(), CopyFromCanvas, "Ctrl+C")],
            GroupEntries(),
            SelectedTextEntries(pageIndex),
            [
                new(I18n.T("organize-page-rotate-left"), turns, async () => await RotateShownPageAsync(pageIndex, -QuarterTurnDegrees)),
                new(I18n.T("organize-page-rotate-right"), turns, async () => await RotateShownPageAsync(pageIndex, QuarterTurnDegrees)),
            ],
            [
                ButtonEntry(I18n.T("page-menu-export-images"), ExportImagesButton, ExportImagesButton_Click),
                new(I18n.T("page-menu-organize"), idle && OrganizeButton.IsEnabled && !_organizing, async () => await EnterOrganizeViewAsync()),
            ],
        ];
    }

    /// <summary>What Ctrl+C would copy now, asked ahead of time (<see cref="CopySelection_Invoked"/>).</summary>
    private bool CanCopyFromCanvas()
    {
        if (_session is not { } session) return false;
        var contentSelected = ContentClipboardReady && ClipboardSelection() is not null;
        var textSelected = !_contentEditMode && SelectedText() is { Length: > 0 };
        return CanvasMenu.CanCopy(contentSelected, textSelected, textSelected && _facade.SelectionAllowed(session.SessionId).IsSuccess);
    }

    /// <summary>Ctrl+C's copy, without the focus check a keyboard accelerator needs.</summary>
    private void CopyFromCanvas()
    {
        if (TryCopyContent()) return;
        CopySelectedDocumentText();
    }

    /// <summary>
    /// Turns the page shown at <paramref name="pageIndex"/> a quarter, as one
    /// undo step, from the page's menu on the canvas (GTK
    /// <c>organize::rotate_shown_page</c>): behind what opening Organize
    /// needs, and the core's own page-turn permission. The reader stays where
    /// they were.
    /// </summary>
    private async Task RotateShownPageAsync(int pageIndex, int deltaDegrees)
    {
        if (_session is not { } session || _organizing || _isBusy || _organizeBusy || _dialogOpen) return;
        if (pageIndex < 0 || pageIndex >= session.PageCount) return;
        if (PaletteCatalog.OrganizeOpenRefusal(session.ContentEditingAllowed) is { } refusal)
        {
            AnnotationStatus.Text = refusal;
            return;
        }
        // An open text editor has writes in flight against the page about to turn.
        if (!await SettleContentEditorForHistoryAsync() || _session?.SessionId != session.SessionId) return;
        ScrollAnchor? anchor = _spans.Count > 0 ? CaptureAnchor() : null;
        OperationResult<DocumentSession> result;
        SetBusy(true);
        _thumbnails.Retire();
        PageEdit edit = new PageEdit.Rotate((uint)pageIndex, deltaDegrees);
        try
        {
            result = await _facade.EditPagesAsync(session.SessionId, edit);
        }
        finally
        {
            SetBusy(false);
            RestoreAnnotationControls();
        }
        if (_session?.SessionId != session.SessionId || _organizing) return;
        // A failure can follow a recorded edit: from here on undo re-reads the layout.
        _pagesEdited = true;
        if (!result.IsSuccess)
        {
            AnnotationStatus.Text = result.Error!.Message;
            var current = await _facade.SessionAsync(session.SessionId);
            if (!current.IsSuccess || _session?.SessionId != session.SessionId || _organizing) return;
            _session = current.Value!;
        }
        else
        {
            _session = result.Value!;
        }
        ShowReorganizedDocument(_session);
        if (anchor is { } kept && _spans.Count > 0)
        {
            var span = _spans[Math.Clamp(kept.PageIndex, 0, _spans.Count - 1)];
            PageScroller.ChangeView(null, span.Top + (kept.Fraction * span.Height), null, disableAnimation: true);
        }
        RefreshSessionCommands();
        if (result.IsSuccess) AnnotationStatus.Text = I18n.T("organize-page-rotated-pending");
    }
}
