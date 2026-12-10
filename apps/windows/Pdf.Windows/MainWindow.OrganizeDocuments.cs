using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Windows.ApplicationModel.DataTransfer;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>Documents/Pages selection and revision-bound block cards, not core grouping rules.</summary>
public sealed partial class MainWindow
{
    private bool _showingOrganizeDocuments = true;
    private ulong _organizeDocumentsGeneration;
    private readonly List<(Button Button, bool Available)> _organizeDocumentActions = [];
    private const string BlockDragFormat = "Vitela.DocumentBlock";
    private string? _organizeBlockDragToken;

    private void OrganizeDocumentsToggle_Click(object sender, RoutedEventArgs e) => ShowOrganizeDocuments(true);
    private void OrganizePagesToggle_Click(object sender, RoutedEventArgs e) => ShowOrganizeDocuments(false);

    private void ShowOrganizeDocuments(bool showDocuments)
    {
        ClearOrganizePageState();
        _showingOrganizeDocuments = showDocuments;
        OrganizeDocumentsToggle.IsChecked = showDocuments;
        OrganizePagesToggle.IsChecked = !showDocuments;
        OrganizeDocumentsScroller.Visibility = showDocuments ? Visibility.Visible : Visibility.Collapsed;
        OrganizeGrid.Visibility = showDocuments ? Visibility.Collapsed : Visibility.Visible;
        OrganizeViewHint.Text = showDocuments ? I18n.T("organize-documents-hint") : I18n.T("organize-pages-hint");
        AnnotationStatus.Text = OrganizeViewHint.Text;
        _thumbnailGeneration++;
        ClearOrganizeDocuments();
        _organizeCards.Clear();
        if (_organizing) BuildOrganizeCards();
    }

    private void ClearOrganizeDocuments()
    {
        StopOrganizeScroll();
        _organizeDocumentsGeneration++;
        _organizeBlockDragToken = null;
        OrganizeDocumentsList.Children.Clear();
        _organizeDocumentActions.Clear();
    }

    private void SetOrganizeDocumentActionsEnabled(bool ready)
    {
        foreach (var (button, available) in _organizeDocumentActions) button.IsEnabled = ready && available;
    }

    private async Task PopulateOrganizeDocumentsAsync()
    {
        ClearOrganizeDocuments();
        if (!_organizing || !_showingOrganizeDocuments || _session is not { } session) return;
        var generation = _organizeDocumentsGeneration;
        bool Current() => generation == _organizeDocumentsGeneration && _session?.SessionId == session.SessionId
            && _organizing && _showingOrganizeDocuments;
        var result = await _facade.DocumentBlocksAsync(session.SessionId);
        if (!Current()) return;
        if (!result.IsSuccess)
        {
            OrganizeDocumentsList.Children.Add(new TextBlock { Text = result.Error!.Message, TextWrapping = TextWrapping.Wrap });
            return;
        }
        var snapshot = result.Value!;
        var covers = new List<(Image Image, uint Page)>();
        OrganizeDocumentsList.Children.Add(CreateOrganizeBlockGap(snapshot, 0, session.SessionId, generation));
        for (var position = 0; position < snapshot.Blocks.Count; position++)
        {
            var block = snapshot.Blocks[position];
            var name = block.Source switch
            {
                DocumentBlockSource.Base => session.DisplayName,
                DocumentBlockSource.Blank => I18n.T("organize-blank-pages"),
                _ => ImportedBlockName(session.SessionId, block.ImportedSourceId),
            };
            if (block.Part is { } part) name = I18n.T("organize-block-title-part", ("name", name), ("part", part));
            var meta = block.Count == 1
                ? I18n.T("organize-block-meta-one", ("first", block.Start + 1))
                : I18n.T("organize-block-meta", ("count", block.Count), ("first", block.Start + 1), ("last", block.Start + block.Count));
            var cover = new Image { Width = 96, Height = 124, Stretch = Stretch.Uniform };
            covers.Add((cover, block.Start));
            var sheets = new Grid { Width = 104, Height = 132 };
            for (var depth = 2; depth >= 1; depth--)
                if (block.Count > depth) sheets.Children.Add(new Border { Width = 96, Height = 124,
                    HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top,
                    Margin = new Thickness(depth * 4, depth * 4, 0, 0), Style = NamedStyle("OrganizeCoverSheetStyle") });
            // .organize-cover: the page render sits on the canvas colour
            sheets.Children.Add(new Border { Width = 96, Height = 124, Child = cover,
                HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top,
                Style = NamedStyle("OrganizeThumbStyle") });
            var details = new StackPanel { Spacing = 4, VerticalAlignment = VerticalAlignment.Center };
            details.Children.Add(new TextBlock { Text = name, Style = NamedStyle("OrganizeBlockNameStyle") });
            details.Children.Add(new TextBlock { Text = meta, Style = NamedStyle("OrganizeBlockMetaStyle") });
            var actions = new Viewer.ToolbarPanel { HorizontalAlignment = HorizontalAlignment.Left };
            var capturedPosition = position;
            // The automation id stays English: UI scripts find the buttons by it.
            void AddAction(ShellIcon icon, string id, string label, DocumentBlockAction action, bool available, int slot = 0)
            {
                var button = CardButton(icon, label);
                AutomationProperties.SetAutomationId(button, $"OrganizeDocument_{position}_{id}");
                _organizeDocumentActions.Add((button, available));
                button.Click += async (_, _) => await EditOrganizeBlockAsync(snapshot, capturedPosition, action, slot, session.SessionId, generation);
                actions.Children.Add(button);
            }
            AddAction(ShellIcon.MoveUp, "Moveup", I18n.T("organize-block-move-up", ("name", name)),
                DocumentBlockAction.Move, position > 0, position - 1);
            AddAction(ShellIcon.MoveDown, "Movedown", I18n.T("organize-block-move-down", ("name", name)),
                DocumentBlockAction.Move, position + 1 < snapshot.Blocks.Count, position + 2);
            AddAction(ShellIcon.RotateLeft, "Rotateleft", I18n.T("organize-block-rotate-left", ("name", name)),
                DocumentBlockAction.RotateLeft, true);
            AddAction(ShellIcon.RotateRight, "Rotateright", I18n.T("organize-block-rotate-right", ("name", name)),
                DocumentBlockAction.RotateRight, true);
            AddAction(ShellIcon.Delete, "Delete", I18n.T("organize-block-delete-named", ("name", name)),
                DocumentBlockAction.Delete, true);
            // Controls wrap below the details in narrow windows; cover remains a native image.
            details.Children.Add(actions);
            var body = new Grid { ColumnSpacing = 12 };
            body.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            body.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            body.Children.Add(sheets);
            Grid.SetColumn(details, 1);
            body.Children.Add(details);
            var card = new Border { Child = body, CanDrag = true, Style = NamedStyle("OrganizeCardStyle") };
            AutomationProperties.SetName(card, I18n.T("organize-block-name", ("title", name), ("meta", meta),
                ("position", position + 1), ("total", snapshot.Blocks.Count)));
            AutomationProperties.SetAutomationId(card, $"OrganizeDocument_{position}");
            card.DragStarting += (_, args) =>
            {
                if (!Current() || _isBusy || _organizeBusy || _dialogOpen) { args.Cancel = true; return; }
                _organizeBlockDragToken = $"{session.SessionId}:{generation}:{capturedPosition}";
                args.Data.SetData(BlockDragFormat, _organizeBlockDragToken);
                args.Data.RequestedOperation = DataPackageOperation.Move;
            };
            card.DropCompleted += (_, _) => _organizeBlockDragToken = null;
            // The row's five controls as named entries (GTK organize/documents/menu.rs):
            // a right-click on the card, or the Menu key / Shift+F10 on one of its buttons.
            var blockCount = snapshot.Blocks.Count;
            async void Run(DocumentBlockAction action, int slot) =>
                await EditOrganizeBlockAsync(snapshot, capturedPosition, action, slot, session.SessionId, generation);
            AttachContextMenu(card, args =>
            {
                if (!Current()) return null;
                var entries = OrganizeBlockMenu.For(!_isBusy && !_organizeBusy && !_dialogOpen, capturedPosition, blockCount);
                return new ContextMenuRequest(card, ContextMenuPointer(args, card),
                [
                    [
                        new(I18n.T("organize-menu-move-up"), entries.MoveUp, () => Run(DocumentBlockAction.Move, capturedPosition - 1)),
                        new(I18n.T("organize-menu-move-down"), entries.MoveDown, () => Run(DocumentBlockAction.Move, capturedPosition + 2)),
                    ],
                    [
                        new(I18n.T("organize-menu-rotate-left"), entries.Rotate, () => Run(DocumentBlockAction.RotateLeft, 0)),
                        new(I18n.T("organize-menu-rotate-right"), entries.Rotate, () => Run(DocumentBlockAction.RotateRight, 0)),
                    ],
                    [new(I18n.T("organize-menu-delete"), entries.Delete, () => Run(DocumentBlockAction.Delete, 0))],
                ]);
            });
            OrganizeDocumentsList.Children.Add(card);
            OrganizeDocumentsList.Children.Add(CreateOrganizeBlockGap(snapshot, position + 1, session.SessionId, generation));
        }
        UpdateOrganizeHeader();
        foreach (var (image, pageIndex) in covers)
        {
            if (!Current()) return;
            if (pageIndex >= session.Pages.Count) continue;
            var rendered = await _facade.RenderPageAsync(session.SessionId, pageIndex,
                ThumbnailDpi(session.Pages[(int)pageIndex], (_xamlRoot?.RasterizationScale ?? 1) * 124 / ThumbnailBox), false);
            if (!Current()) return;
            if (!rendered.IsSuccess) { ToolTipService.SetToolTip(image, rendered.Error!.Message); continue; }
            var bitmap = await MaterializeBitmapAsync(rendered.Value!);
            if (!Current()) return;
            image.Source = bitmap;
        }
    }

    private Border CreateOrganizeBlockGap(DocumentBlocksSnapshot snapshot, int slot, string sessionId, ulong generation)
    {
        var gap = new Border { AllowDrop = true, Style = NamedStyle("OrganizeGapStyle") };
        void Clear() => gap.Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent);
        bool Ready(DragEventArgs args) => _session?.SessionId == sessionId && generation == _organizeDocumentsGeneration
            && !_isBusy && !_organizeBusy && !_dialogOpen && _organizeBlockDragToken is not null && args.DataView.Contains(BlockDragFormat);
        gap.DragOver += (_, args) =>
        {
            args.AcceptedOperation = Ready(args) ? DataPackageOperation.Move : DataPackageOperation.None;
            if (Ready(args)) gap.Background = ThemeBrush("VitelaAccentFillBrush");
            else Clear();
            args.Handled = true;
        };
        gap.DragLeave += (_, _) => Clear();
        gap.Drop += async (_, args) =>
        {
            var deferral = args.GetDeferral();
            try
            {
                Clear();
                if (!Ready(args)) return;
                var payload = await args.DataView.GetDataAsync(BlockDragFormat) as string;
                if (!Ready(args) || payload != _organizeBlockDragToken) return;
                var prefix = $"{sessionId}:{generation}:";
                if (payload is null || !payload.StartsWith(prefix, StringComparison.Ordinal)
                    || !int.TryParse(payload[prefix.Length..], out var position)) return;
                if (position < 0 || position >= snapshot.Blocks.Count || slot == position || slot == position + 1) return;
                await EditOrganizeBlockAsync(snapshot, position, DocumentBlockAction.Move, slot, sessionId, generation);
                args.Handled = true;
            }
            finally { Clear(); deferral.Complete(); }
        };
        return gap;
    }

    private async Task EditOrganizeBlockAsync(DocumentBlocksSnapshot snapshot, int position, DocumentBlockAction action, int slot,
        string sessionId, ulong generation)
    {
        if (_session?.SessionId != sessionId || generation != _organizeDocumentsGeneration || !_showingOrganizeDocuments) return;
        await EditPagesAsync(new PageEdit.Block(snapshot, position, action, slot),
            action == DocumentBlockAction.Delete ? I18n.T("organize-document-deleted-pending")
                : action == DocumentBlockAction.Move ? I18n.T("organize-document-moved-pending")
                : I18n.T("organize-document-rotated-pending"), _ => { });
    }
}
