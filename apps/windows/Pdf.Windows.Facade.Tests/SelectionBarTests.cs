using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>The rules of the bar beside selected text (GTK #768, #870).</summary>
internal static class SelectionBarTests
{
    public static Task RunAsync()
    {
        Check(SelectionBar.MayShow(offered: true, dragging: false, modeOn: false, toolArmed: false, organizing: false, dialogOpen: false), "a finished selection while reading");
        for (var blocked = 0; blocked < 6; blocked++)
        {
            Check(!SelectionBar.MayShow(offered: blocked != 0, dragging: blocked == 1, modeOn: blocked == 2,
                toolArmed: blocked == 3, organizing: blocked == 4, dialogOpen: blocked == 5), $"hidden by condition {blocked}");
        }

        Check(SelectionBar.Around([]) is null, "no lines, no box");
        Check(SelectionBar.Around([new(100, 500, 200, 12), new(80, 484, 150, 12)]) == new AnnotationRect(80, 484, 220, 28), "a box around every line");

        Check(SelectionBar.Query("  two\r\nlines \t of   text\n") == "two lines of text", "words joined by single spaces");
        Check(SelectionBar.Query(" \n ") == "", "nothing but space");
        return Task.CompletedTask;
    }

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }
}
