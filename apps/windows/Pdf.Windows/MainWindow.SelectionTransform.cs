using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;
using VirtualKey = Windows.System.VirtualKey;

namespace Pdf.Windows;

/// <summary>
/// The position card's Mirror and Rotate buttons (GTK #946, #948): the selected
/// images and shapes turned over, or round by a quarter or a typed angle, as one,
/// about the middle of their box. Hidden for text alone; text among other items is refused.
/// </summary>
public sealed partial class MainWindow
{
    private StackPanel? _transformRow;
    private readonly TextBlock _angleCaption = new() { VerticalAlignment = VerticalAlignment.Center };
    private readonly TextBox _angleField = new() { MinWidth = 0 };
    /// <summary>What the field was last written with, to tell one being typed in from a stale one.</summary>
    private string _angleText = "";

    private StackPanel BuildTransformRow() => _transformRow = new StackPanel
    {
        Spacing = 4,
        Children =
        {
            EditHint(I18n.T("mirror-title")),
            TransformButtons(turning: false),
            TransformButtons(turning: true),
            BuildAngleField(),
        },
    };

    private Grid TransformButtons(bool turning) => TextButtons(SelectionTransform.Buttons
        .Where(button => button.Change.Kind == ContentTransformKind.Turn == turning)
        .Select(button => (I18n.T(button.Label), I18n.T(button.Name), I18n.T(button.Name), (Func<Task>)(() => TransformSelectionAsync(button.Change)))));

    private Grid BuildAngleField()
    {
        AutomationProperties.SetAutomationId(_angleField, "SelectionAngle");
        _angleField.LostFocus += async (_, _) => await CommitAngleAsync();
        _angleField.KeyDown += async (_, args) =>
        {
            if (args.Key is not (VirtualKey.Enter or VirtualKey.Escape)) return;
            args.Handled = true;
            if (args.Key == VirtualKey.Enter) await CommitAngleAsync();
            else _angleField.Text = _angleText;
        };
        var unit = EditHint("°");
        unit.VerticalAlignment = VerticalAlignment.Center;
        var row = new Grid { ColumnSpacing = 4 };
        foreach (var width in new[] { GridLength.Auto, new GridLength(1, GridUnitType.Star), GridLength.Auto })
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = width });
        foreach (var part in new FrameworkElement[] { _angleCaption, _angleField, unit })
        {
            Grid.SetColumn(part, row.Children.Count);
            row.Children.Add(part);
        }
        return row;
    }

    /// <summary>As the fields above it: what is being typed stays while it is about the <paramref name="same"/> selection.</summary>
    private void RefreshTransformRow(bool editable, bool same)
    {
        var selection = ClipboardSelection() is { } selected && selected.Images.Count + selected.Paths.Count > 0 ? selected : null;
        _transformRow!.Visibility = selection is null ? Visibility.Collapsed : Visibility.Visible;
        var angle = selection?.LoneImage?.Turn?.Degrees;
        var text = selection is null ? "" : AngleField.Shown(angle ?? 0, comma: I18n.Active == Language.Spanish);
        if (!same || !AngleTyped) _angleField.Text = text;
        _angleText = text;
        _angleField.IsEnabled = editable;
        _angleCaption.Text = I18n.T(angle is null ? "rotate-by" : "rotate-angle");
        AutomationProperties.SetName(_angleField, I18n.T(angle is null ? "rotate-by-name" : "rotate-angle-name"));
    }

    private bool AngleTyped => _angleField.IsEnabled && _angleField.Text != _angleText;

    private Task CommitAngleAsync() => CommitTypedAsync(() => RecordAngleAsync(settling: false));

    /// <summary>False when what was typed is no angle, or the page or the core refused it.</summary>
    private async Task<bool> RecordAngleAsync(bool settling)
    {
        if (!AngleTyped) return true;
        // The selection it was typed for is gone, or something else is under way.
        if (_geometrySubject is not { } subject || subject != SelectedGeometry() || ClipboardSelection() is not { } selection || !TypedChangesAllowed(settling))
        {
            _angleField.Text = _angleText;
            return true;
        }
        if (AngleField.Parse(_angleField.Text) is not { } typed)
        {
            _angleField.Text = _angleText;
            AnnotationStatus.Text = I18n.T("rotate-invalid");
            return false;
        }
        var by = AngleField.By(selection.LoneImage?.Turn?.Degrees, typed);
        if (by == 0)
        {
            _angleField.Text = _angleText;
            return true;
        }
        return await RecordTypedAsync(subject, _angleField, _angleText, () => TransformSelectionAsync(new(ContentTransformKind.Turn, by)));
    }

    private Task<bool> TransformSelectionAsync(ContentTransform change) => ChangeSelectionAsync(
        (session, selection) => _facade.TransformContentSelectionAsync(session, selection, change),
        refusal => SelectionTransform.RefusalKey(change, refusal), SelectionTransform.DoneKey(change), editsImages: true);
}
