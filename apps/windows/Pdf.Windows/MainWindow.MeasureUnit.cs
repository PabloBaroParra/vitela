using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

namespace Pdf.Windows;

/// <summary>
/// The status bar's page size and the unit it is written in (GTK #763, #853).
/// Clicking the size opens the units; the choice is remembered between runs.
/// </summary>
public sealed partial class MainWindow
{
    private MeasureUnitStore _measureUnitStore = new(MeasureUnitStore.DefaultPath);
    private MeasureUnit _measureUnit;

    private void BuildMeasureUnitMenu()
    {
        _measureUnit = _measureUnitStore.Load();
        var menu = new MenuFlyout();
        foreach (var unit in MeasureUnits.All)
        {
            var item = new RadioMenuFlyoutItem { Text = I18n.T(unit.Key()), GroupName = "measure-unit", IsChecked = unit == _measureUnit };
            item.Click += (_, _) => ChooseMeasureUnit(unit);
            menu.Items.Add(item);
        }
        PageDimensionsButton.Flyout = menu;
        ToolTipService.SetToolTip(PageDimensionsButton, I18n.T("editor-page-dimensions"));
    }

    private void ChooseMeasureUnit(MeasureUnit unit)
    {
        if (unit == _measureUnit) return;
        _measureUnit = unit;
        _measureUnitStore.Save(unit);
        ShowPageSize(_firstVisiblePage);
        RefreshGeometryCard();
    }

    /// <summary>The size of the first page on screen, as it is turned. A page without one leaves nothing to click.</summary>
    private void ShowPageSize(int pageIndex)
    {
        var text = _session?.Pages is { } pages && pageIndex >= 0 && pageIndex < pages.Count
            ? PageSizeText.Display(pages[pageIndex].WidthPt, pages[pageIndex].HeightPt, _measureUnit)
            : "";
        PageDimensionsText.Text = text;
        PageDimensionsButton.IsEnabled = text.Length > 0;
        AutomationProperties.SetName(PageDimensionsButton, I18n.T("editor-page-dimensions-name", ("size", text)));
    }
}
