using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>What a comment's card says (GTK #877 to #883).</summary>
internal static class CommentTests
{
    public static Task WordsDatesAsync()
    {
        var zone = TimeZoneInfo.CreateCustomTimeZone("test", TimeSpan.FromHours(2), "test", "test");
        var now = new DateTimeOffset(2026, 3, 1, 0, 30, 0, TimeSpan.FromHours(2));
        foreach (var (date, words) in new (string?, string?)[]
        {
            // 22:07 in London is already the next day here.
            ("D:20260228220700Z", "Today, 00:07"),
            ("D:20260301000700+02'00'", "Today, 00:07"),
            ("D:20260228235900+02'00'", "Yesterday"),
            ("D:20260227120000-05'30'", "27 Feb"),
            ("D:20260305120000Z", "5 Mar"),
            ("D:20251212120000Z", "12 Dec 2025"),
            // The ends of the calendar, which a file may well name.
            ("D:99991231235959Z", "31 Dec 9999"), ("D:00010101000000+02'00'", null), ("D:00010102000000Z", "2 Jan 1"),
            ("D:20261399000000Z", null), ("yesterday", null), ("", null), (null, null),
        })
            Check(CommentDate.Words(date, now, zone) == words, $"{date} reads {CommentDate.Words(date, now, zone)}, not {words}");
        return Task.CompletedTask;
    }

    private static void Check(bool value, string message)
    {
        if (!value) throw new InvalidOperationException(message);
    }
}
