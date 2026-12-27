using System.Globalization;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

/// <summary>
/// The status bar's page size (GTK #763): in the chosen unit, width first, in
/// any culture, and nothing at all for a page that has no usable size.
/// </summary>
internal static class PageSizeTextTests
{
    public static Task RunAsync()
    {
        Equal("216 × 279 mm", PageSizeText.Display(612, 792), "Letter");
        Equal("297 × 210 mm", PageSizeText.Display(842, 595), "landscape A4 keeps width first");
        Equal("21.6 × 27.9 cm", PageSizeText.Display(612, 792, MeasureUnit.Cm), "Letter in centimetres");
        Equal("8.50 × 11.00 in", PageSizeText.Display(612, 792, MeasureUnit.In), "Letter in inches");
        Equal("612 × 792 pt", PageSizeText.Display(612, 792, MeasureUnit.Pt), "Letter in points");
        Equal("", PageSizeText.Display(0, 792, MeasureUnit.In), "no width");
        Equal("", PageSizeText.Display(612, double.NaN), "no height");
        Equal("", PageSizeText.Display(double.PositiveInfinity, 792), "an endless page");

        var culture = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = new CultureInfo("es-ES");
            Equal("5080 × 5080 mm", PageSizeText.Display(14400, 14400), "no group separator in Spanish");
            Equal("21.6 × 27.9 cm", PageSizeText.Display(612, 792, MeasureUnit.Cm), "the same decimal mark in Spanish");
        }
        finally
        {
            CultureInfo.CurrentCulture = culture;
        }

        Equal("Page size (width × height). Click to change the unit", I18n.T("editor-page-dimensions"), "the tooltip says which number is which");
        return Task.CompletedTask;
    }

    private static void Equal(string expected, string actual, string message)
    {
        if (expected != actual) throw new InvalidOperationException($"{message}: expected '{expected}', got '{actual}'");
    }
}
