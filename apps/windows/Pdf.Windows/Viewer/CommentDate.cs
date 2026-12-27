using System.Globalization;
using Pdf.Windows.Localization;

namespace Pdf.Windows.Viewer;

/// <summary>
/// A comment's date as its card shows it — "Today, 22:07", "Yesterday",
/// "12 Dec", "12 Dec 2025" — relative to now, in the reader's time zone.
/// </summary>
internal static class CommentDate
{
    /// <summary>
    /// <paramref name="pdfDate"/> is the core's full form,
    /// <c>D:YYYYMMDDHHmmSS</c> then <c>Z</c> or <c>+HH'mm'</c>. Null when
    /// there is none, or it names no real moment.
    /// </summary>
    public static string? Words(string? pdfDate, DateTimeOffset now, TimeZoneInfo zone)
    {
        if (pdfDate is null || !pdfDate.StartsWith("D:", StringComparison.Ordinal)) return null;
        var text = pdfDate[2..].Replace("Z", "+00:00").Replace("'", ":").TrimEnd(':');
        if (!DateTimeOffset.TryParseExact(text, "yyyyMMddHHmmsszzz", CultureInfo.InvariantCulture, DateTimeStyles.None, out var moment)) return null;
        var (local, today) = (TimeZoneInfo.ConvertTime(moment, zone), TimeZoneInfo.ConvertTime(now, zone).Date);
        if (local.Date == today) return I18n.T("comments-date-today", ("time", local.ToString("HH:mm", CultureInfo.InvariantCulture)));
        if (local.Date == today.AddDays(-1)) return I18n.T("comments-date-yesterday");
        var month = I18n.T("comments-month", ("month", local.Month));
        return local.Year == today.Year
            ? I18n.T("comments-date-day", ("day", local.Day), ("month", month))
            // As text: a number would be grouped, "2,025".
            : I18n.T("comments-date-day-year", ("day", local.Day), ("month", month), ("year", local.Year.ToString(CultureInfo.InvariantCulture)));
    }
}
