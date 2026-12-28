using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The position card's Mirror and Rotate buttons (GTK #946, #948): the selected
/// images and shapes turned over or round by a quarter, as one, about the
/// middle of their box. Hidden for text alone; text among other items is refused.
/// </summary>
public sealed partial class MainWindow
{
    private StackPanel? _transformRow;

    private StackPanel BuildTransformRow() => _transformRow = new StackPanel
    {
        Spacing = 4,
        Children =
        {
            EditHint(I18n.T("mirror-title")),
            TransformButtons(turning: false),
            TransformButtons(turning: true),
        },
    };

    private Grid TransformButtons(bool turning) => TextButtons(SelectionTransform.Buttons
        .Where(button => button.Change.Kind == ContentTransformKind.Turn == turning)
        .Select(button => (I18n.T(button.Label), I18n.T(button.Name), I18n.T(button.Name), (Func<Task>)(() => TransformSelectionAsync(button.Change)))));

    private void RefreshTransformRow() =>
        _transformRow!.Visibility = ClipboardSelection() is { } selection && selection.Images.Count + selection.Paths.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    private Task TransformSelectionAsync(ContentTransform change) => ChangeSelectionAsync(
        (session, selection) => _facade.TransformContentSelectionAsync(session, selection, change),
        refusal => SelectionTransform.RefusalKey(change, refusal), SelectionTransform.DoneKey(change), editsImages: true);
}
