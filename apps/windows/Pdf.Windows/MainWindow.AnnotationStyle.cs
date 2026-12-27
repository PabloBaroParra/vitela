using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The width, opacity and line style of the selected annotation (GTK #821,
/// #825, #829, #832): three menus of presets beside Restyle, each choice one
/// undo step.
/// </summary>
public sealed partial class MainWindow
{
    private readonly DropDownButton _strokeWidthButton = new();
    private readonly DropDownButton _opacityButton = new();
    private readonly DropDownButton _dashButton = new();

    private void BuildAnnotationStyleMenus()
    {
        BuildStyleMenu(_strokeWidthButton, I18n.T("annotate-stroke-width"), AnnotationStyles.Widths, width => $"{width} pt",
            style => style.Stroke?.WidthPt, (style, width) => style.WithStroke(stroke => stroke with { WidthPt = width }));
        BuildStyleMenu(_opacityButton, I18n.T("annotate-opacity"), AnnotationStyles.Opacities, percent => $"{percent}%",
            style => style.OpacityPercent, (style, percent) => style with { OpacityPercent = percent });
        BuildStyleMenu(_dashButton, I18n.T("annotate-dash"), AnnotationStyles.Dashes, DashName,
            style => style.Stroke?.Dash, (style, dash) => style.WithStroke(stroke => stroke with { Dash = dash }));
    }

    private static string DashName(DashPattern dash) => I18n.T(dash switch
    {
        DashPattern.Dashed => "annotate-dash-dashed",
        DashPattern.Dotted => "annotate-dash-dotted",
        _ => "annotate-dash-solid",
    });

    /// <summary>One menu of presets; the one the selected annotation has is marked when it opens.</summary>
    private void BuildStyleMenu<T>(DropDownButton button, string name, IReadOnlyList<T> presets, Func<T, string> label,
        Func<AnnotationStyle, T?> read, Func<AnnotationStyle, T, AnnotationStyle?> change) where T : struct
    {
        button.Content = name;
        button.IsEnabled = false;
        AutomationProperties.SetName(button, name);
        var menu = new MenuFlyout();
        foreach (var preset in presets)
        {
            var item = new RadioMenuFlyoutItem { Text = label(preset), GroupName = name, Tag = preset };
            item.Click += async (_, _) => await ChangeSelectedStyleAsync(style => change(style, preset));
            menu.Items.Add(item);
        }
        menu.Opening += (_, _) =>
        {
            var current = SelectedStyled()?.Style is { } style ? read(style) : null;
            foreach (var item in menu.Items.OfType<RadioMenuFlyoutItem>()) item.IsChecked = current is { } value && value.Equals(item.Tag);
        };
        button.Flyout = menu;
    }

    private Annotation? SelectedStyled() =>
        _annotationState?.Annotations.SingleOrDefault(annotation => annotation.Id == _selectedAnnotationId && annotation.Style is not null);

    private void UpdateAnnotationStyleMenus(bool editable)
    {
        var style = editable ? SelectedStyled()?.Style : null;
        _opacityButton.IsEnabled = style is not null;
        _strokeWidthButton.IsEnabled = _dashButton.IsEnabled = style?.Stroke is not null;
    }

    private async Task ChangeSelectedStyleAsync(Func<AnnotationStyle, AnnotationStyle?> change)
    {
        if (_isBusy || _dialogOpen || _session is not { } session || SelectedStyled() is not { } before
            || change(before.Style!) is not { } style || style == before.Style) return;
        SetBusy(true);
        try
        {
            var result = await _facade.SetAnnotationStyleAsync(session.SessionId, before, style);
            if (_session?.SessionId != session.SessionId) return;
            if (!result.IsSuccess) { AnnotationStatus.Text = result.Error!.Message; return; }
            _annotationState = result.Value!;
            AnnotationStatus.Text = I18n.T("annotate-restyled");
            RedrawAnnotations();
        }
        finally
        {
            SetBusy(false);
            RestoreAnnotationControls();
        }
    }

    /// <summary>Gives a drawn line the style's dash. A dash is square-ended, as the core writes it.</summary>
    private static void ApplyDash(Shape line, AnnotationStyle? style)
    {
        if (AnnotationStyles.DashUnits(style) is not { } units) return;
        var dashes = new DoubleCollection();
        foreach (var unit in units) dashes.Add(unit);
        line.StrokeDashArray = dashes;
        line.StrokeStartLineCap = line.StrokeEndLineCap = line.StrokeDashCap = PenLineCap.Flat;
    }
}
