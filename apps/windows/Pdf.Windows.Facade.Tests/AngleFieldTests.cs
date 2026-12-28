using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>The typed angle (GTK #948) and the proportions an image at an odd angle keeps.</summary>
internal static class AngleFieldTests
{
    public static Task RunAsync()
    {
        foreach (var (degrees, text) in new[]
        {
            (0.0, "0"), (-0.0, "0"), (-0.001, "0"), (359.999, "0"), (30.0, "30"), (100.0, "100"), (-12.5, "-12.5"), (0.125, "0.13"),
            (180.0, "180"), (-180.0, "180"), (-179.999, "180"), (180.004, "180"), (270.0, "-90"), (-725.0, "-5"),
        })
            Check(AngleField.Shown(degrees, comma: false) == text, $"{degrees} reads {AngleField.Shown(degrees, comma: false)}");
        Check(AngleField.Shown(-12.5, comma: true) == "-12,5", "a comma in Spanish");
        Check(AngleField.Parse(" 12,5° ") == 12.5 && AngleField.Parse("45 °") == 45 && AngleField.Parse("°") is null && AngleField.Parse("a45") is null, "typed with its sign");

        // One image is turned to the angle; anything else by it.
        Check(AngleField.By(30, 45) == 15 && AngleField.By(null, 45) == 45, "to an angle, or by it");
        Check(AngleField.By(30.001, 30) == 0 && AngleField.By(-90, 270) == 0 && AngleField.By(null, 360) == 0, "it is there already");

        var box = new AnnotationRect(100, 500, 200, 40);
        foreach (var (left, bottom) in new[] { (true, true), (true, false), (false, true), (false, false) })
        {
            // The held corner's opposite stays; the floor is 4 pt for the shorter side.
            var anchor = new AnnotationPoint(left ? 300 : 100, bottom ? 540 : 500);
            foreach (var (across, up, scale) in new[] { (2.0, 1.1, 2.0), (0.2, 0.5, 0.5), (-1.5, 0.3, 1.5), (0.001, 0.0, 0.1) })
            {
                var to = BoxFrame.PulledInProportion(box, anchor, new(anchor.X + (left ? -200 : 200) * across, anchor.Y + (bottom ? -40 : 40) * up));
                Check(Near(to.Width, 200 * scale) && Near(to.Height, 40 * scale), $"{across} {up}: {to}");
                Check((Near(to.X, anchor.X) || Near(to.X + to.Width, anchor.X)) && (Near(to.Y, anchor.Y) || Near(to.Y + to.Height, anchor.Y)), $"the corner moved: {to}");
            }
        }
        var tiny = new AnnotationRect(0, 0, 2, 2);
        Check(BoxFrame.PulledInProportion(tiny, new(0, 0), new(1, 1)) == tiny, "one under the floor is not made larger by a pull inwards");

        foreach (var rotation in Enum.GetValues<PageRotation>())
        foreach (var width in new[] { true, false })
        {
            var matched = SelectionArrange.MatchedInProportion(box, 400, width, rotation);
            var along = width == rotation is PageRotation.None or PageRotation.Clockwise180;
            Check(Near(along ? matched.Width : matched.Height, 400) && Near(matched.Width / matched.Height, 5), $"{rotation} {width}: {matched}");
        }
        return Task.CompletedTask;
    }

    private static bool Near(double a, double b) => Math.Abs(a - b) < 1e-9;

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException($"Angle field: {message}");
    }
}
