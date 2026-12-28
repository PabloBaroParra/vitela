using System.Globalization;

namespace Pdf.Windows.Viewer;

/// <summary>
/// The position card's angle, in degrees clockwise as the page is drawn (GTK
/// <c>inspector/angle.rs</c>). One image has an angle, which the field shows
/// and sets; shapes and several items have none, so there the field turns
/// them by what is typed and reads 0 again.
/// </summary>
internal static class AngleField
{
    /// <summary>Over -180 and up to 180, to two decimals and with no zeros at the end.</summary>
    public static string Shown(double degrees, bool comma)
    {
        var turn = Math.Round(degrees, 2, MidpointRounding.AwayFromZero) % 360;
        turn = turn > 180 ? turn - 360 : turn <= -180 ? turn + 360 : turn;
        // Adding it leaves no minus on a zero.
        var text = (turn + 0.0).ToString("0.##", CultureInfo.InvariantCulture);
        return comma ? text.Replace('.', ',') : text;
    }

    /// <summary>What was typed, its sign ° allowed; null when it is no number.</summary>
    public static double? Parse(string text) => BoxFrame.ParseLength(text.Trim().TrimEnd('°'));

    /// <summary>How far to turn for <paramref name="typed"/>, from the angle one image is at.</summary>
    public static double By(double? angle, double typed)
    {
        // Typed as it reads: it is there already, to the field's precision.
        if (angle is { } now && Shown(typed, comma: false) == Shown(now, comma: false)) return 0;
        return (typed - (angle ?? 0)) % 360;
    }
}
