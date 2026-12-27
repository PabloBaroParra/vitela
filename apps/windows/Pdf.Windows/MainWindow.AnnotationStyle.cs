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
/// The width, opacity and line style of annotations (GTK #821 to #834): three
/// menus of presets beside Restyle. While the ink or shape tool is armed they
/// set what it draws next; otherwise they change the selected annotation, each
/// choice one undo step.
/// </summary>
public sealed partial class MainWindow
{
    private DrawingPresetStore _drawingPresets = new(DrawingPresetStore.DefaultPath);
    private DrawingStyles _drawingStyles = new();
    private readonly DropDownButton _strokeWidthButton = new();
    private readonly DropDownButton _opacityButton = new();
    private readonly DropDownButton _dashButton = new();

    /// <summary>Takes the drawing styles and recent colours <paramref name="store"/> holds, and keeps later choices there.</summary>
    private void UseDrawingPresets(DrawingPresetStore store)
    {
        _drawingPresets = store;
        _drawingStyles = new();
        _markupColors = new();
        store.Load(_drawingStyles, _markupColors);
    }

    private void SaveDrawingPresets() => _drawingPresets.Save(_drawingStyles, _markupColors);

    private void BuildAnnotationStyleMenus()
    {
        UseDrawingPresets(_drawingPresets);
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

    /// <summary>One menu of presets; the current one is marked when it opens.</summary>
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
            item.Click += async (_, _) => await ChangeStyleAsync(style => change(style, preset));
            menu.Items.Add(item);
        }
        menu.Opening += (_, _) =>
        {
            var current = CurrentStyle is { } style ? read(style) : null;
            foreach (var item in menu.Items.OfType<RadioMenuFlyoutItem>()) item.IsChecked = current is { } value && value.Equals(item.Tag);
        };
        button.Flyout = menu;
    }

    private Annotation? SelectedStyled() =>
        _annotationState?.Annotations.SingleOrDefault(annotation => annotation.Id == _selectedAnnotationId && annotation.Style is not null);

    /// <summary>What the menus show and change: the armed drawing tool's style, or else the selected annotation's.</summary>
    private AnnotationStyle? CurrentStyle => _armedAnnotation is null ? SelectedStyled()?.Style : _drawingStyles.For(_armedAnnotation);

    private void UpdateAnnotationStyleMenus()
    {
        var editable = _annotationState?.EditingAllowed == true && !_organizing && !_isBusy;
        var style = editable ? CurrentStyle : null;
        _opacityButton.IsEnabled = style is not null;
        _strokeWidthButton.IsEnabled = _dashButton.IsEnabled = style?.Stroke is not null;
    }

    private async Task ChangeStyleAsync(Func<AnnotationStyle, AnnotationStyle?> change)
    {
        if (_armedAnnotation is not { } tool) await ChangeSelectedStyleAsync(change);
        else if (_drawingStyles.For(tool) is { } current && change(current) is { } style && _drawingStyles.Set(tool, style)) SaveDrawingPresets();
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
