using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>The exact position and size fields (GTK #885): the page as it is seen, and back to PDF space.</summary>
internal static class BoxFrameTests
{
    public static Task RunAsync()
    {
        var rect = new AnnotationRect(110, 220, 40, 30);
        // The same box of a 200 by 300 sheet whose corner is at 10, 20, at each turn.
        foreach (var (page, seen) in new[]
        {
            (new PageDimensions(200, 300, PageRotation.None, 10, 20), new ShownBox(100, 70, 40, 30)),
            (new PageDimensions(300, 200, PageRotation.Clockwise90, 10, 20), new ShownBox(200, 100, 30, 40)),
            (new PageDimensions(200, 300, PageRotation.Clockwise180, 10, 20), new ShownBox(60, 200, 40, 30)),
            (new PageDimensions(300, 200, PageRotation.Clockwise270, 10, 20), new ShownBox(70, 60, 30, 40)),
        })
        {
            var was = BoxFrame.Shown(rect, page);
            Check(was == seen, $"{page.Rotation} reads {was}");
            Check(BoxFrame.ToPdf(rect, was, was, page.Rotation) == rect, $"{page.Rotation}: nothing typed moves nothing");
            foreach (var field in Enum.GetValues<BoxField>())
            {
                var now = BoxFrame.Edited(was, field, BoxFrame.Of(was, field) + 12, locked: false);
                var landed = BoxFrame.Shown(BoxFrame.ToPdf(rect, was, now, page.Rotation), page);
                Check(landed == now, $"{page.Rotation} {field}: asked {now}, landed {landed}");
            }
        }

        // An axis nobody typed in is exactly what it was, however many decimals it has.
        var a4 = new PageDimensions(595.276, 841.89, PageRotation.None);
        var odd = new AnnotationRect(1.0 / 3, 2.0 / 3, 100.0 / 7, 200.0 / 7);
        var start = BoxFrame.Shown(odd, a4);
        var moved = BoxFrame.ToPdf(odd, start, BoxFrame.Edited(start, BoxField.X, 50, locked: true), a4.Rotation);
        Check(moved.Y == odd.Y && moved.Width == odd.Width && moved.Height == odd.Height, "typing X changes something else");

        var box = new ShownBox(10, 10, 40, 20);
        Check(BoxFrame.Edited(box, BoxField.Width, 80, locked: true) == box with { Width = 80, Height = 40 }
            && BoxFrame.Edited(box, BoxField.Height, 10, locked: true) == box with { Width = 20, Height = 10 }
            && BoxFrame.Edited(box, BoxField.Width, 80, locked: false) == box with { Width = 80 }, "the lock keeps the proportion, both ways");
        var rule = box with { Height = 0 };
        Check(BoxFrame.Edited(rule, BoxField.Width, 80, locked: true) == rule with { Width = 80 }, "a rule has no proportion to keep");

        Check(BoxFrame.Accepts(box, box with { Left = -40 }, a4) && !BoxFrame.Accepts(box, box with { Left = -41 }, a4)
            && !BoxFrame.Accepts(box, box with { Top = 842 }, a4) && !BoxFrame.Accepts(box, box with { Left = double.NaN }, a4), "a box must keep touching the page");
        Check(BoxFrame.Accepts(box, box with { Width = 4 }, a4) && !BoxFrame.Accepts(box, box with { Width = 3.9 }, a4) && !BoxFrame.Accepts(box, box with { Height = 14_401 }, a4)
            && !BoxFrame.Accepts(rule, rule with { Height = 5 }, a4) && BoxFrame.Accepts(rule, rule with { Left = 20 }, a4), "a side must be one a drag could give");

        foreach (var (text, value) in new (string, double?)[] { ("12.5", 12.5), (" 12,5 ", 12.5), ("-3", -3), ("", null), ("1.000,5", null), ("1,2,3", null), ("12 mm", null), ("1e3", null), ("NaN", null) })
            Check(BoxFrame.ParseLength(text) == value, $"'{text}' reads {BoxFrame.ParseLength(text)}");

        Check(MeasureUnit.Mm.Coordinate(72, comma: false) == "25.4" && MeasureUnit.Mm.Coordinate(72, comma: true) == "25,4" && MeasureUnit.In.Coordinate(36, comma: false) == "0.50", "a position reads at its unit's precision");
        foreach (var unit in MeasureUnits.All) Check(Math.Abs(unit.ToPoints(unit.OfPoints(123.4)) - 123.4) < 1e-9, $"{unit} goes back to points");
        return Task.CompletedTask;
    }

    private static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
}
