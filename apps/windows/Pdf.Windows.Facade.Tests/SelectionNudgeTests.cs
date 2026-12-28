using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>The arrow keys on the selection (GTK #898).</summary>
internal static class SelectionNudgeTests
{
    public static Task RunAsync()
    {
        Check(SelectionNudge.Pressed("Right", ShortcutModifiers.None) == (1, 0) && SelectionNudge.Pressed("Left", ShortcutModifiers.None) == (-1, 0), "one point across");
        Check(SelectionNudge.Pressed("Down", ShortcutModifiers.Shift) == (0, 10) && SelectionNudge.Pressed("Up", ShortcutModifiers.Shift) == (0, -10), "ten with Shift");
        foreach (var held in new[] { ShortcutModifiers.Control, ShortcutModifiers.Menu, ShortcutModifiers.Windows, ShortcutModifiers.Control | ShortcutModifiers.Shift })
            Check(SelectionNudge.Pressed("Right", held) is null, $"{held} makes it another key");
        Check(SelectionNudge.Pressed("Home", ShortcutModifiers.None) is null, "Home is not an arrow");

        AnnotationRect box = new(110, 220, 40, 30);
        foreach (var rotation in Enum.GetValues<PageRotation>())
        {
            var quarter = rotation is PageRotation.Clockwise90 or PageRotation.Clockwise270;
            var page = quarter ? new PageDimensions(300, 200, rotation, 10, 20) : new PageDimensions(200, 300, rotation, 10, 20);
            var was = BoxFrame.Shown(box, page);
            foreach (var step in new (double Right, double Down)[] { (1, 0), (-10, 0), (0, 10), (0, -1) })
            {
                var moved = SelectionNudge.Moved(box, step, page)!;
                var now = BoxFrame.Shown(moved, page);
                Check(Math.Abs(now.Left - was.Left - step.Right) < 1e-9 && Math.Abs(now.Top - was.Top - step.Down) < 1e-9, $"{rotation} {step}: {now}");
                Check(moved.Width == box.Width && moved.Height == box.Height, $"{rotation} {step} resized it");
            }
            Check(SelectionNudge.Moved(box, (was.Width + page.WidthPt, 0), page) is null && SelectionNudge.Moved(box, (0, -was.Top - was.Height - 1), page) is null, $"{rotation} left the page");
            Check(SelectionNudge.Moved(box, (-was.Left - was.Width, 0), page) is not null, $"{rotation} may touch the edge");
        }
        return Task.CompletedTask;
    }

    private static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
}
