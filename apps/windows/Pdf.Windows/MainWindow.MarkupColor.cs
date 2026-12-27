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
/// The colour button of the bar beside selected text (GTK #866). What it picks
/// is used by every way of marking text: the bar, the page's right-click menu
/// and a drag with an armed tool. Picking keeps the selection and the bar, so
/// the next click marks in the new colour.
/// </summary>
public sealed partial class MainWindow
{
    private MarkupColors _markupColors = new();

    private PdfCoreColor CoreColorFor(AnnotationKind kind)
    {
        var color = _markupColors.For(kind);
        return new PdfCoreColor(color.R, color.G, color.B);
    }

    private static string ColorName(AnnotationColor color) =>
        MarkupColors.KeyOf(color) is { } key ? I18n.T(key) : MarkupColors.Hex(color);

    /// <summary>A square of the colour, outlined so white and near-white still show.</summary>
    private static Rectangle ColorChip(AnnotationColor color) => new()
    {
        Width = 16,
        Height = 16,
        RadiusX = 3,
        RadiusY = 3,
        Fill = new SolidColorBrush(global::Windows.UI.Color.FromArgb(255, color.R, color.G, color.B)),
        Stroke = new SolidColorBrush(global::Windows.UI.Color.FromArgb(204, 128, 128, 128)),
        StrokeThickness = 1,
    };

    private void WireMarkupColorButton(Button button)
    {
        var flyout = new Flyout();
        // Rebuilt on every opening, so a colour Restyle just used is there.
        flyout.Opening += (_, _) => flyout.Content = MarkupColorChoices(flyout, button);
        button.Flyout = flyout;
        ShowMarkupColor(button);
    }

    private void ShowMarkupColor(Button button)
    {
        var name = I18n.T("selection-markup-color", ("color", ColorName(_markupColors.Current)));
        button.Content = ColorChip(_markupColors.Current);
        AutomationProperties.SetName(button, name);
        ToolTipService.SetToolTip(button, name);
    }

    /// <summary>One button per colour; clicking it closes <paramref name="flyout"/> and hands the colour to <paramref name="pick"/>.</summary>
    private StackPanel ColorSwatches(Flyout flyout, IEnumerable<AnnotationColor> colors, Action<AnnotationColor> pick)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        foreach (var color in colors)
        {
            var swatch = new Button { Content = ColorChip(color), Style = NamedStyle("EditTileButtonStyle"), Padding = new Thickness(6) };
            AutomationProperties.SetName(swatch, ColorName(color));
            ToolTipService.SetToolTip(swatch, ColorName(color));
            swatch.Click += (_, _) =>
            {
                flyout.Hide();
                pick(color);
            };
            row.Children.Add(swatch);
        }
        return row;
    }

    private StackPanel MarkupColorChoices(Flyout flyout, Button button)
    {
        StackPanel Row(IEnumerable<AnnotationColor> colors) => ColorSwatches(flyout, colors, color =>
        {
            _markupColors.Choose(color);
            SaveDrawingPresets();
            ShowMarkupColor(button);
            RestoreAnnotationControls(); // the first recent colour enables their menu
        });

        var choices = new StackPanel { Spacing = 6, Children = { Row(MarkupColors.Presets.Select(preset => preset.Color)) } };
        if (_markupColors.Recent.Count > 0)
        {
            choices.Children.Add(new TextBlock { Text = I18n.T("annotate-recent-colors") });
            choices.Children.Add(Row(_markupColors.Recent));
        }
        return choices;
    }
}
