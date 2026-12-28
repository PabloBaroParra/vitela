namespace Pdf.Windows.Viewer;

/// <summary>The unit on-screen lengths are shown in (GTK #853). Stored lengths stay in points.</summary>
public enum MeasureUnit { Mm, Cm, In, Pt }

/// <summary>What each <see cref="MeasureUnit"/> is called, measures and rounds to.</summary>
public static class MeasureUnits
{
    /// <summary>Every unit, in menu order. Millimetres come first and are the default.</summary>
    public static IReadOnlyList<MeasureUnit> All { get; } = [MeasureUnit.Mm, MeasureUnit.Cm, MeasureUnit.In, MeasureUnit.Pt];

    /// <summary>The symbol after a number, and the unit's name in the settings file.</summary>
    public static string Symbol(this MeasureUnit unit) => unit switch
    {
        MeasureUnit.Cm => "cm",
        MeasureUnit.In => "in",
        MeasureUnit.Pt => "pt",
        _ => "mm",
    };

    /// <summary>The unit a symbol names; millimetres for anything else.</summary>
    public static MeasureUnit Parse(string? symbol) => All.FirstOrDefault(unit => unit.Symbol() == symbol);

    /// <summary>The locale key of the unit's menu entry.</summary>
    public static string Key(this MeasureUnit unit) => "editor-unit-" + unit.Symbol();

    /// <summary><paramref name="points"/> in this unit.</summary>
    public static double OfPoints(this MeasureUnit unit, double points) => unit switch
    {
        MeasureUnit.Cm => points * 2.54 / 72.0,
        MeasureUnit.In => points / 72.0,
        MeasureUnit.Pt => points,
        _ => points * 25.4 / 72.0,
    };

    /// <summary><paramref name="value"/> of this unit in points.</summary>
    public static double ToPoints(this MeasureUnit unit, double value) => value / unit.OfPoints(1);

    /// <summary><paramref name="points"/> in this unit without its symbol, at the precision of a position; Spanish writes a comma.</summary>
    public static string Coordinate(this MeasureUnit unit, double points, bool comma)
    {
        var text = unit.OfPoints(points).ToString(unit is MeasureUnit.Cm or MeasureUnit.In ? "F2" : "F1", System.Globalization.CultureInfo.InvariantCulture);
        return comma ? text.Replace('.', ',') : text;
    }

    /// <summary>The decimals a page size is written with.</summary>
    public static int SizeDecimals(this MeasureUnit unit) => unit switch
    {
        MeasureUnit.Cm => 1,
        MeasureUnit.In => 2,
        _ => 0,
    };
}
