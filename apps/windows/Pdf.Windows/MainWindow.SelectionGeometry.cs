using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;
using VirtualKey = Windows.System.VirtualKey;

namespace Pdf.Windows;

/// <summary>
/// The selected content's exact position and size (GTK #885): X, Y, W and H in
/// the chosen unit, counted from the displayed page's top-left corner. Enter
/// or leaving a field records what a drag of that kind records, one undo step;
/// what the page cannot take puts the field back.
/// </summary>
public sealed partial class MainWindow
{
    /// <summary>What the fields describe: typed for one selection, a value never lands on another.</summary>
    private sealed record GeometrySubject(string SessionId, QuickActionsSelection Kind, uint PageIndex, AnnotationRect Bounds);

    private Border? _geometryCard;
    private readonly TextBlock _geometryTitle = new();
    private readonly TextBox[] _geometryFields = [new(), new(), new(), new()];
    private readonly TextBlock[] _geometryUnits = [new(), new()];
    private readonly ToggleButton _geometryLock = new();
    private TextBlock? _obliqueHint;
    /// <summary>What the lock was at before an image at an odd angle held it on.</summary>
    private bool? _lockBeforeOblique;
    private GeometrySubject? _geometrySubject;
    private MeasureUnit _geometryUnit;
    /// <summary>What the fields were last written with, to tell one being typed in from a stale one.</summary>
    private readonly string[] _geometryTexts = ["", "", "", ""];
    private QuickActionsSelection? _geometryLockKind;
    /// <summary>A typed value is being recorded: the fields are read again once it landed, not before.</summary>
    private bool _committingGeometry;
    private Task _geometryCommit = Task.CompletedTask;

    private Border BuildGeometryCard()
    {
        _geometryTitle.Style = NamedStyle("EditCardTitleStyle");
        var grid = new Grid { ColumnSpacing = 4, RowSpacing = 4 };
        foreach (var width in new[] { GridLength.Auto, new GridLength(1, GridUnitType.Star), GridLength.Auto, new GridLength(1, GridUnitType.Star), GridLength.Auto, GridLength.Auto })
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = width });
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        void Place(FrameworkElement element, int column, int row)
        {
            element.VerticalAlignment = VerticalAlignment.Center;
            Grid.SetColumn(element, column);
            Grid.SetRow(element, row);
            grid.Children.Add(element);
        }

        foreach (var field in Enum.GetValues<BoxField>())
        {
            var box = _geometryFields[(int)field];
            var (column, row) = ((int)field % 2 * 2, (int)field / 2);
            // Narrow, so the grid fits the narrowest tools panel.
            box.MinWidth = 0;
            AutomationProperties.SetAutomationId(box, "SelectionGeometry" + field);
            Place(new TextBlock { Text = I18n.T(field switch { BoxField.X => "edit-inspector-x", BoxField.Y => "edit-inspector-y", BoxField.Width => "edit-inspector-width", _ => "edit-inspector-height" }) }, column, row);
            Place(box, column + 1, row);
            box.LostFocus += async (_, _) => await CommitGeometryAsync(field);
            box.KeyDown += async (_, args) =>
            {
                if (args.Key is not (VirtualKey.Enter or VirtualKey.Escape)) return;
                args.Handled = true;
                if (args.Key == VirtualKey.Enter) await CommitGeometryAsync(field);
                else box.Text = _geometryTexts[(int)field];
            };
        }
        for (var row = 0; row < 2; row++)
        {
            _geometryUnits[row].Style = NamedStyle("EditHintStyle");
            Place(_geometryUnits[row], 4, row);
        }
        ToolbarIcon(_geometryLock, ShellIcon.AspectLock, I18n.T("edit-inspector-lock"), size: EditIconSize, tint: IconTint.Accent);
        _geometryLock.Style = NamedStyle("EditTileToggleStyle");
        Place(_geometryLock, 5, 0);
        Grid.SetRowSpan(_geometryLock, 2);

        var content = new StackPanel { Spacing = 8 };
        content.Children.Add(_geometryTitle);
        content.Children.Add(grid);
        content.Children.Add(_obliqueHint = EditHint(I18n.T("edit-inspector-lock-oblique")));
        foreach (var row in BuildArrangeRows()) content.Children.Add(row);
        _geometryCard = EditCardBorder(content);
        _geometryCard.Visibility = Visibility.Collapsed;
        AutomationProperties.SetAutomationId(_geometryCard, "EditGeometryCard");
        return _geometryCard;
    }

    private GeometrySubject? SelectedGeometry() =>
        _session is { } session && _contentEditMode && !_organizing && !ContentEditorOpen && QuickActionsSelected() is { } selected
            && selected.PageIndex < session.Pages.Count
            ? new(session.SessionId, selected.Kind, selected.PageIndex, selected.Bounds) : null;

    /// <summary>
    /// Reads the selection into the fields. One being typed in is left alone
    /// for as long as the selection, its box and the unit are the same.
    /// </summary>
    private void RefreshGeometryCard()
    {
        // The bounds shown while an edit lands are a preview, not the page's.
        if (_geometryCard is null || _committingGeometry || ContentEditInFlight) return;
        var subject = SelectedGeometry();
        _geometryCard.Visibility = subject is null ? Visibility.Collapsed : Visibility.Visible;
        var same = subject == _geometrySubject && _geometryUnit == _measureUnit;
        (_geometrySubject, _geometryUnit) = (subject, _measureUnit);
        if (subject is null)
        {
            _geometryLockKind = null;
            return;
        }
        var shown = BoxFrame.Shown(subject.Bounds, _session!.Pages[(int)subject.PageIndex]);
        _geometryTitle.Text = I18n.T(subject.Kind switch
        {
            QuickActionsSelection.Several => "edit-inspector-group",
            QuickActionsSelection.TextBlock => "edit-inspector-text",
            QuickActionsSelection.Image => "edit-inspector-image",
            _ => "edit-inspector-shape",
        }, ("page", subject.PageIndex + 1));
        var resizes = subject.Kind is QuickActionsSelection.Image or QuickActionsSelection.Shape;
        var editable = ContentEditButton.IsEnabled || _isBusy;
        foreach (var field in Enum.GetValues<BoxField>())
        {
            var (box, value) = (_geometryFields[(int)field], BoxFrame.Of(shown, field));
            var text = Coordinate(value);
            if (!same || box.Text == _geometryTexts[(int)field]) box.Text = text;
            _geometryTexts[(int)field] = text;
            box.IsEnabled = editable && (!BoxFrame.IsSize(field) || (resizes && !BoxFrame.IsFlat(value)));
            AutomationProperties.SetName(box, I18n.T(field switch { BoxField.X => "edit-inspector-x-name", BoxField.Y => "edit-inspector-y-name", BoxField.Width => "edit-inspector-width-name", _ => "edit-inspector-height-name" },
                ("unit", _measureUnit.Symbol())));
        }
        RefreshArrangeRows(subject, editable, same);
        foreach (var unit in _geometryUnits) unit.Text = _measureUnit.Symbol();
        // A picture stretched by one typed side is almost never wanted; a shape often is.
        if (_geometryLockKind != subject.Kind) (_geometryLock.IsChecked, _lockBeforeOblique) = (subject.Kind == QuickActionsSelection.Image, null);
        _geometryLockKind = subject.Kind;
        // In words under the fields: a disabled button shows no tooltip.
        var oblique = subject.Kind == QuickActionsSelection.Image && _selectedContentImage is { Oblique: true };
        _obliqueHint!.Visibility = oblique ? Visibility.Visible : Visibility.Collapsed;
        if (oblique) (_lockBeforeOblique, _geometryLock.IsChecked) = (_lockBeforeOblique ?? _geometryLock.IsChecked, true);
        else if (_lockBeforeOblique is { } chosen) (_geometryLock.IsChecked, _lockBeforeOblique) = (chosen, null);
        _geometryLock.IsEnabled = editable && resizes && !oblique && !BoxFrame.IsFlat(shown.Width) && !BoxFrame.IsFlat(shown.Height);
    }

    private string Coordinate(double points) => _measureUnit.Coordinate(points, comma: I18n.Active == Language.Spanish);

    /// <summary>
    /// Records what was typed into <paramref name="field"/>, or puts the field
    /// back; after the value typed before it, when that is still being recorded.
    /// </summary>
    private Task CommitGeometryAsync(BoxField field) => CommitTypedAsync(() => RecordGeometryAsync(field, settling: false));

    private Task CommitTypedAsync(Func<Task<bool>> record)
    {
        return _geometryCommit = AfterAsync(_geometryCommit);

        async Task AfterAsync(Task earlier)
        {
            // Its own caller hears of a fault; it does not stop this one.
            await earlier.ConfigureAwait(ConfigureAwaitOptions.ContinueOnCapturedContext | ConfigureAwaitOptions.SuppressThrowing);
            await record();
        }
    }

    /// <summary>
    /// Before the document is written or left: records a value typed without
    /// Enter, as leaving the field would. The caller already holds the window
    /// busy, and finds it so again. False when a value was refused and put back:
    /// the status line says why, and the caller must not write over that.
    /// </summary>
    private async Task<bool> SettleGeometryAsync()
    {
        await _geometryCommit.ConfigureAwait(ConfigureAwaitOptions.ContinueOnCapturedContext | ConfigureAwaitOptions.SuppressThrowing);
        // Asked again each time: another field may be typed in while one is recorded.
        while (_geometrySubject is not null)
        {
            var typed = Enum.GetValues<BoxField>().Where(Typed).Take(1).ToArray();
            if (typed is [] && !AngleTyped) break;
            var busy = _isBusy;
            var recording = typed is [var field] ? RecordGeometryAsync(field, settling: true) : RecordAngleAsync(settling: true);
            _geometryCommit = recording;
            var taken = await recording;
            SetBusy(busy);
            if (!taken) return false;
        }
        return true;

        bool Typed(BoxField field) => _geometryFields[(int)field] is { IsEnabled: true } box && box.Text != _geometryTexts[(int)field];
    }

    /// <summary>False when the page or the core refused what was typed.</summary>
    private async Task<bool> RecordGeometryAsync(BoxField field, bool settling)
    {
        var (box, written) = (_geometryFields[(int)field], _geometryTexts[(int)field]);
        if (!box.IsEnabled || box.Text == written) return true;
        // The selection it was typed for is gone, or something else is under way.
        if (_geometrySubject is not { } subject || subject != SelectedGeometry() || _geometryUnit != _measureUnit || !TypedChangesAllowed(settling))
        {
            box.Text = written;
            return true;
        }
        var page = _session!.Pages[(int)subject.PageIndex];
        var was = BoxFrame.Shown(subject.Bounds, page);
        var typed = BoxFrame.ParseLength(box.Text) is { } value ? _measureUnit.ToPoints(value) : double.NaN;
        // Retyped as it reads: the box is already there, to the field's precision.
        if (Coordinate(typed) == written)
        {
            box.Text = written;
            return true;
        }
        var now = BoxFrame.Edited(was, field, typed, _geometryLock.IsChecked == true);
        if (!BoxFrame.Accepts(was, now, page))
        {
            box.Text = written;
            AnnotationStatus.Text = I18n.T("edit-inspector-invalid");
            return false;
        }
        return await RecordTypedAsync(subject, box, written,
            () => ApplyGeometryAsync(subject, BoxFrame.ToPdf(subject.Bounds, was, now, page.Rotation), BoxFrame.IsSize(field)));
    }

    private bool TypedChangesAllowed(bool settling) => settling ? _session!.ContentEditingAllowed && !ContentEditInFlight : QuickChangesAllowed;

    /// <summary>Records what was typed into <paramref name="box"/> with the card held still, and then reads the page into it again.</summary>
    private async Task<bool> RecordTypedAsync(GeometrySubject subject, TextBox box, string written, Func<Task<bool>> record)
    {
        _committingGeometry = true;
        var (text, contentBase) = (box.Text, _contentBaseGeneration);
        try
        {
            return await record();
        }
        finally
        {
            _committingGeometry = false;
            // The fields read the page again: the box where it landed, or where it
            // stayed. What was typed meanwhile, for the same item, is left to be recorded;
            // on a new content base the item's id may name its neighbour, so it is not.
            var landed = SelectedGeometry();
            _geometrySubject = contentBase == _contentBaseGeneration && landed is { } && landed with { Bounds = subject.Bounds } == subject ? landed : null;
            if (box.Text == text) box.Text = written;
            RefreshGeometryCard();
        }
    }

    /// <summary>Through the door a drag of the same kind goes through: the same command, refusals and undo step.</summary>
    private Task<bool> ApplyGeometryAsync(GeometrySubject subject, AnnotationRect to, bool resize)
    {
        var (dx, dy) = (to.X - subject.Bounds.X, to.Y - subject.Bounds.Y);
        return subject.Kind switch
        {
            QuickActionsSelection.Several => MoveSelectionAsync(subject.SessionId, _contentSelection!, dx, dy),
            QuickActionsSelection.TextBlock => MoveTextBlockAsync(subject.SessionId, _selectedTextBlock!, dx, dy),
            QuickActionsSelection.Image => RecordImageBoundsAsync(subject.SessionId, _selectedContentImage!, to, resize),
            _ => RecordPathBoundsAsync(subject.SessionId, _selectedContentPath!, to, resize),
        };
    }
}
