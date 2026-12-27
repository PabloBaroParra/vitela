using Pdf.Windows.Facade;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

/// <summary>The unit on-screen lengths are shown in (GTK #853), and the file that remembers it.</summary>
internal static class MeasureUnitTests
{
    public static Task RunAsync()
    {
        foreach (var (unit, inch) in new[] { (MeasureUnit.Mm, 25.4), (MeasureUnit.Cm, 2.54), (MeasureUnit.In, 1.0), (MeasureUnit.Pt, 72.0) })
        {
            Check(Math.Abs(unit.OfPoints(72) - inch) < 1e-9, $"an inch in {unit}");
            Check(MeasureUnits.Parse(unit.Symbol()) == unit, $"{unit} reads back");
            Check(I18n.T(unit.Key()).Contains($"({unit.Symbol()})"), $"{unit} has a menu entry");
        }
        foreach (var text in new[] { null, "", "MM", "inch", "px" }) Check(MeasureUnits.Parse(text) == MeasureUnit.Mm, $"'{text}' is millimetres");

        var root = Path.Combine(Path.GetTempPath(), "vitela-measure-unit-" + Guid.NewGuid().ToString("N"));
        try
        {
            var path = Path.Combine(root, "nested", "measure-unit.txt");
            Check(new MeasureUnitStore(path).Load() == MeasureUnit.Mm, "no file is millimetres");
            foreach (var unit in MeasureUnits.All)
            {
                Check(new MeasureUnitStore(path).Save(unit), $"{unit} is written");
                Check(new MeasureUnitStore(path).Load() == unit, $"{unit} survives a restart");
            }
            File.WriteAllText(path, "in\r\nanything after the first line\r\n");
            Check(new MeasureUnitStore(path).Load() == MeasureUnit.In, "a line ending does not hide the unit");
            File.WriteAllText(path, "furlong");
            Check(new MeasureUnitStore(path).Load() == MeasureUnit.Mm, "an unknown unit is millimetres");
            // A folder where the file should be: neither read nor written, and never thrown.
            Check(!new MeasureUnitStore(root).Save(MeasureUnit.Pt) && new MeasureUnitStore(root).Load() == MeasureUnit.Mm, "an unusable path fails quietly");
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
        return Task.CompletedTask;
    }

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }
}
