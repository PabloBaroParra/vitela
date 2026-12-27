using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

internal static class DrawingPresetStoreTests
{
    public static Task RunAsync()
    {
        AnnotationStyle plain = new(100, new(1, DashPattern.Solid)), dashed = new(75, new(4, DashPattern.Dashed)), dotted = new(10, new(12, DashPattern.Dotted));
        AnnotationColor red = new(200, 0, 0), ink = new(1, 2, 0xAB);
        var root = Path.Combine(Path.GetTempPath(), "vitela-drawing-presets-" + Guid.NewGuid().ToString("N"));
        var path = Path.Combine(root, "nested", "drawing-presets.txt");
        (DrawingStyles Styles, MarkupColors Colors) Load(string from)
        {
            var (styles, colors) = (new DrawingStyles(), new MarkupColors());
            new DrawingPresetStore(from).Load(styles, colors);
            return (styles, colors);
        }
        void CheckDefaults(string from, string message)
        {
            var (styles, colors) = Load(from);
            Check(styles.For(AnnotationKind.Ink) == plain && styles.For(AnnotationKind.Shape) == plain && colors.Recent.Count == 0, message);
        }
        try
        {
            CheckDefaults(path, "no file is the defaults");

            var (styles, colors) = (new DrawingStyles(), new MarkupColors());
            styles.Set(AnnotationKind.Ink, dashed);
            styles.Set(AnnotationKind.Shape, dotted);
            colors.Remember(red);
            colors.Choose(ink);
            Check(new DrawingPresetStore(path).Save(styles, colors), "the presets are written");
            var (again, recent) = Load(path);
            Check(again.For(AnnotationKind.Ink) == dashed && again.For(AnnotationKind.Shape) == dotted, "each tool gets its style back");
            Check(recent.Recent.SequenceEqual([ink, red]), "recent colours keep their order");
            Check(recent.Current == MarkupColors.Presets[0].Color, "new marks start in yellow");

            foreach (var damaged in new[] { "", "ink", "ink 5 75 dashed", "ink 4 0 dashed", "ink 4 75 wavy", "ink 4 75 1", "ink 300 75 solid", "ink -4 75 solid", "highlight 4 75 solid", "recent #12 red #GG0000 0102AB" })
            {
                File.WriteAllText(path, damaged);
                CheckDefaults(path, $"'{damaged}' is ignored");
            }
            File.WriteAllText(path, "ink broken\nshape 4 75 dashed\nrecent #C80000 nonsense #0102ab #C80000\n");
            (again, recent) = Load(path);
            Check(again.For(AnnotationKind.Ink) == plain && again.For(AnnotationKind.Shape) == dashed && recent.Recent.SequenceEqual([red, ink]), "a damaged line does not lose the others");

            // A folder where the file should be: neither read nor written, and never thrown.
            Check(!new DrawingPresetStore(root).Save(styles, colors), "an unusable path is reported");
            CheckDefaults(root, "an unusable path is the defaults");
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
