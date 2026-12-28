using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>The rotation handle (GTK #950): where it is, and what a drag of it comes to.</summary>
internal static class TurnHandleTests
{
    public static Task RunAsync()
    {
        // Over the box; under it at the top of the page; inside a box as tall as the page; on the page for one that runs off it.
        Placed(new(100, 200, 60, 40), 600, 800, at: (130, 176), foot: (130, 200));
        Placed(new(100, 10, 60, 40), 600, 800, at: (130, 74), foot: (130, 50));
        Placed(new(0, 0, 600, 800), 600, 800, at: (300, 24), foot: (300, 0));
        Placed(new(-100, 200, 60, 40), 600, 800, at: (6, 176), foot: (-70, 200));

        AnnotationPoint centre = new(300, 400), from = new(300, 500);
        foreach (var degrees in new[] { 10.0, 90, 179, -45, -170 })
        {
            // Drawn, down is more: the file's Y the other way round.
            var to = TurnHandle.About(new(300, -400), new(300, -500), degrees);
            Check(TurnHandle.Turned(centre, from, new(to.Left, -to.Top)) is { } turn && Near(turn, degrees), $"{degrees}");
        }
        var right = TurnHandle.About(new(0, 0), new(0, -10), 90);
        Check(Near(right.Left, 10) && Near(right.Top, 0), "clockwise from the top is to the right");
        Check(TurnHandle.Turned(centre, from, centre) is null && TurnHandle.Turned(centre, centre, from) is null, "no telling on the centre");

        foreach (var (at, turn, steps, settled) in new[]
        {
            (0, 44.3, false, 44.3), (20, 40, false, 40), (0, 88.2, false, 90), (0, 87.9, false, 87.9), (0, -1.9, false, 0),
            (20, 71, false, 70), (20, 90, false, 90), (0, -179, false, 180), (170, 9, false, 10),
            (0, 37, true, 30), (0, 38, true, 45), (20, 2, true, -5), (20, 29, true, 25), (-170, -20, true, -25.0),
        })
            Check(Near(TurnHandle.Settled(at, turn, steps), settled), $"{at} {turn} {steps}: {TurnHandle.Settled(at, turn, steps)}");

        // A bar over or under the box stays off the handle; beside it there is nothing to stay off.
        PlacedRect wide = new(10, 300, 380, 40);
        var (over, under) = (ContentQuickActions.BarOrigin(wide, 200, 30, 400, 800)!.Value, ContentQuickActions.BarOrigin(wide, 200, 30, 400, 800, (30, 0))!.Value);
        Check(over.Y - under.Y == 30 && over.X == under.X, "the bar over the box clears the handle");
        PlacedRect high = wide with { Top = 5 };
        Check(ContentQuickActions.BarOrigin(high, 200, 30, 400, 800, (0, 30))!.Value.Y - ContentQuickActions.BarOrigin(high, 200, 30, 400, 800)!.Value.Y == 30, "and so does one under it");
        return Task.CompletedTask;
    }

    private static void Placed(PlacedRect box, double width, double height, (double, double) at, (double, double) foot)
    {
        var place = TurnHandle.Place(box, width, height);
        Check((place.At.Left, place.At.Top) == at && (place.Foot.Left, place.Foot.Top) == foot, $"{box}: {place}");
    }

    private static bool Near(double a, double b) => Math.Abs(a - b) < 1e-9;

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException($"Turn handle: {message}");
    }
}
