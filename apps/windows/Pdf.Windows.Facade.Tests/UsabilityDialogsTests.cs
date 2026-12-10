using System.Text.RegularExpressions;
using Pdf.Windows.Localization;
using Pdf.Windows.Viewer;

/// <summary>
/// The dialog and naming rules the GTK shell settled in #737/#738, held
/// against the Windows sources: the sample passwords stay out of release
/// builds, Open and Save as read "Open PDF…" and "Save as…", no dialog makes
/// a destructive answer its default, and the saved-signature offer starts on
/// Use (or Draw new), never on Delete.
/// </summary>
internal static class UsabilityDialogsTests
{
    public static Task RunAsync()
    {
        SamplesAreOfferedOnlyInDebugBuilds();
        TheDebugScanCatchesAnUngatedSample();
        OpenAndSaveAsAreNamedWithAnEllipsis();
        DestructiveLabelsAreRecognised();
        NoDialogDefaultsToADestructiveAnswer();
        TheDefaultScanCatchesADestructiveDefault();
        TheSavedSignatureOfferStartsOnUseOrDrawNew();
        return Task.CompletedTask;
    }

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }

    private static void Equal<T>(T expected, T actual, string message)
    {
        if (!EqualityComparer<T>.Default.Equals(expected, actual))
            throw new InvalidOperationException($"{message}: expected {expected}, got {actual}");
    }

    /// <summary>What shows or opens the samples, whose menu names their passwords.</summary>
    private static readonly string[] SampleTokens =
    [
        "editor-sample", "home-quick-sample", "editor-idle-status-sample",
        "OpenSampleFileAsync", "OpenSamplePlain_Click", "OpenSampleAes128_Click", "OpenSampleRc4128_Click",
    ];

    /// <summary>
    /// GTK #737: the Open sample menu, its Home action and the idle hint that
    /// mentions the sample exist only in debug builds. Every shell line that
    /// names one sits inside an <c>#if DEBUG</c> branch, and the XAML, which
    /// cannot be compiled out, declares none of them.
    /// </summary>
    private static void SamplesAreOfferedOnlyInDebugBuilds()
    {
        var shell = ShellSources();
        var ungated = new List<string>();
        foreach (var file in Directory.EnumerateFiles(shell, "*.cs", SearchOption.AllDirectories))
        {
            var relative = Path.GetRelativePath(shell, file);
            if (IsOutsideTheShipped(relative)) continue;
            ungated.AddRange(UngatedSampleLines(File.ReadAllText(file)).Select(line => $"{relative}: {line}"));
        }
        Check(ungated.Count == 0, "sample UI outside #if DEBUG:\n" + string.Join("\n", ungated));

        var xaml = File.ReadAllText(Path.Combine(shell, "MainWindow.xaml"));
        foreach (var token in SampleTokens)
            Check(!xaml.Contains(token, StringComparison.Ordinal), $"MainWindow.xaml names {token}, which a release build would show");

        // The pre-DEBUG wording is gone from the release hint.
        Equal("Choose a PDF file to view.", I18n.T("editor-idle-status"), "the release idle hint");
        Check(I18n.T("editor-idle-status-sample").Contains("sample", StringComparison.Ordinal), "the debug idle hint offers the sample");
    }

    private static void TheDebugScanCatchesAnUngatedSample()
    {
        const string gated = "#if DEBUG\nT(\"editor-sample\");\n#endif\n";
        Equal(0, UngatedSampleLines(gated).Count, "a gated line");
        Equal(1, UngatedSampleLines("T(\"home-quick-sample\");\n").Count, "an ungated line");
        Equal(1, UngatedSampleLines("#if DEBUG\n#else\nOpenSampleFileAsync();\n#endif\n").Count, "the release branch");
        Equal(1, UngatedSampleLines("#if !DEBUG\nOpenSampleFileAsync();\n#endif\n").Count, "a negated condition");
        Equal(0, UngatedSampleLines("#if DEBUG\n#if X\nOpenSampleFileAsync();\n#endif\n#endif\n").Count, "nested under DEBUG");
    }

    /// <summary>The lines of <paramref name="source"/> that name a sample outside a DEBUG-only branch.</summary>
    private static List<string> UngatedSampleLines(string source)
    {
        // One entry per open #if: whether the branch being read is debug-only.
        var debugOnly = new Stack<bool>();
        var conditions = new Stack<string>();
        var found = new List<string>();
        foreach (var raw in source.Split('\n'))
        {
            var line = raw.Trim();
            if (line.StartsWith("#if ", StringComparison.Ordinal))
            {
                var condition = line[4..].Trim();
                conditions.Push(condition);
                debugOnly.Push(condition == "DEBUG");
                continue;
            }
            if (line.StartsWith("#elif", StringComparison.Ordinal) || line.StartsWith("#else", StringComparison.Ordinal))
            {
                if (debugOnly.Count > 0) { debugOnly.Pop(); debugOnly.Push(false); }
                continue;
            }
            if (line.StartsWith("#endif", StringComparison.Ordinal))
            {
                if (debugOnly.Count > 0) { debugOnly.Pop(); conditions.Pop(); }
                continue;
            }
            if (line.StartsWith("//", StringComparison.Ordinal) || line.StartsWith("///", StringComparison.Ordinal)) continue;
            if (!SampleTokens.Any(token => line.Contains(token, StringComparison.Ordinal))) continue;
            if (!debugOnly.Contains(true)) found.Add(line);
        }
        return found;
    }

    /// <summary>
    /// GTK #737: the open command is "Open PDF…" wherever it is named, and the
    /// Windows Save button, which always asks where to write, is "Save as…".
    /// </summary>
    private static void OpenAndSaveAsAreNamedWithAnEllipsis()
    {
        var english = Messages("en.ftl");
        var spanish = Messages("es.ftl");
        foreach (var key in new[] { "home-open-file", "home-quick-open", "home-shortcut-open", "editor-open" })
        {
            Equal("Open PDF…", english[key], $"en {key}");
            Equal("Abrir PDF…", spanish[key], $"es {key}");
        }
        Equal("Open PDF… (Ctrl+O)", english["editor-open-tooltip"], "en editor-open-tooltip");
        Equal("Abrir PDF… (Ctrl+O)", spanish["editor-open-tooltip"], "es editor-open-tooltip");
        Equal("Save as…", english["editor-save"], "en editor-save");
        Equal("Guardar como…", spanish["editor-save"], "es editor-save");
        Equal("Save as… (Ctrl+S)", english["editor-save-tooltip"], "en editor-save-tooltip");
        Equal("Guardar como… (Ctrl+S)", spanish["editor-save-tooltip"], "es editor-save-tooltip");

        foreach (var (language, messages, stale) in new[]
        {
            ("en", english, new[] { "Open file", "Open file…", "Open PDF", "Save as" }),
            ("es", spanish, new[] { "Abrir archivo", "Abrir archivo…", "Abrir PDF", "Guardar como" }),
        })
        {
            var old = messages.Where(message => stale.Contains(message.Value)).Select(message => message.Key).ToArray();
            Check(old.Length == 0, $"{language} still names the command the old way: {string.Join(", ", old)}");
        }

        var open = PaletteCatalog.Entries.Single(entry => entry.Command == PaletteCommand.Open);
        Equal("Open PDF…", open.Title, "the palette's Open title");
        Equal("Abrir PDF…", open.SpanishTitle, "the palette's Spanish Open title");
        Equal("Open PDF…", ShellShortcuts.Open.Name, "the shortcut card's Open row");
    }

    private static void DestructiveLabelsAreRecognised()
    {
        foreach (var label in new[] { "Delete", "Delete page", "Remove from Recent", "Discard", "Replace", "Overwrite", "Replace font and edit" })
            Check(DialogDefaults.IsDestructive(label), $"\"{label}\" is destructive");
        foreach (var label in new[] { "Save", "Use", "Draw new", "Restore", "Import anyway", "Unlock", "Go", "Move", "Cancel", "Not now", "" })
            Check(!DialogDefaults.IsDestructive(label), $"\"{label}\" is not destructive");
    }

    /// <summary>
    /// GTK #737: a suggested primary may be the default, a destructive one
    /// never — Enter must not delete, discard or overwrite. Every
    /// <c>new ContentDialog</c> in the shell is read for its buttons' English
    /// labels and the default it names.
    /// </summary>
    private static void NoDialogDefaultsToADestructiveAnswer()
    {
        var shell = ShellSources();
        var dialogs = 0;
        var violations = new List<string>();
        foreach (var file in Directory.EnumerateFiles(shell, "*.cs", SearchOption.AllDirectories))
        {
            var relative = Path.GetRelativePath(shell, file);
            if (IsOutsideTheShipped(relative)) continue;
            var source = File.ReadAllText(file);
            dialogs += Regex.Matches(source, @"new ContentDialog\b").Count;
            violations.AddRange(DestructiveDefaults(source).Select(violation => $"{relative}: {violation}"));
        }
        Check(dialogs >= 20, $"the scan found only {dialogs} dialogs; the pattern is stale");
        Check(violations.Count == 0, "dialogs that default to a destructive answer:\n" + string.Join("\n", violations));
    }

    private static void TheDefaultScanCatchesADestructiveDefault()
    {
        Equal(1, DestructiveDefaults("new ContentDialog { PrimaryButtonText = \"Delete\", DefaultButton = ContentDialogButton.Primary, };").Count, "literal");
        Equal(1, DestructiveDefaults("new ContentDialog { PrimaryButtonText = I18n.T(\"split-replace\"), DefaultButton = ContentDialogButton.Primary };").Count, "translated");
        Equal(1, DestructiveDefaults("new ContentDialog { SecondaryButtonText = I18n.T(\"open-unsaved-discard\"), DefaultButton = x ? ContentDialogButton.Close : ContentDialogButton.Secondary };").Count, "ternary secondary");
        Equal(0, DestructiveDefaults("new ContentDialog { PrimaryButtonText = I18n.T(\"split-replace\"), DefaultButton = ContentDialogButton.Close };").Count, "close default");
        Equal(0, DestructiveDefaults("new ContentDialog { PrimaryButtonText = I18n.T(\"open-unsaved-save\"), SecondaryButtonText = \"Discard\", DefaultButton = ContentDialogButton.Primary };").Count, "safe primary");
    }

    /// <summary>One line per dialog in <paramref name="source"/> whose default button carries a destructive label.</summary>
    private static List<string> DestructiveDefaults(string source)
    {
        var found = new List<string>();
        foreach (Match match in Regex.Matches(source, @"new ContentDialog\b"))
        {
            var body = Initializer(source, match.Index + match.Length);
            if (body is null) continue;
            var defaults = Property(body, "DefaultButton") is { } expression
                ? Regex.Matches(expression, @"ContentDialogButton\.(\w+)").Select(button => button.Groups[1].Value).ToHashSet()
                : [];
            foreach (var (button, property) in new[] { ("Primary", "PrimaryButtonText"), ("Secondary", "SecondaryButtonText") })
            {
                if (!defaults.Contains(button) || Property(body, property) is not { } text) continue;
                foreach (var label in Labels(text).Where(DialogDefaults.IsDestructive))
                    found.Add($"{button} \"{label}\" is a default");
            }
        }
        return found;
    }

    /// <summary>The object initializer that starts at the first <c>{</c> after <paramref name="from"/>, braces balanced.</summary>
    private static string? Initializer(string source, int from)
    {
        var open = source.IndexOf('{', from);
        if (open < 0) return null;
        var depth = 0;
        for (var index = open; index < source.Length; index++)
        {
            if (source[index] == '{') depth++;
            else if (source[index] == '}' && --depth == 0) return source[open..(index + 1)];
        }
        return null;
    }

    /// <summary>The expression assigned to <paramref name="name"/> in an initializer, up to its comma or line end.</summary>
    private static string? Property(string body, string name) =>
        Regex.Match(body, $@"\b{name}\s*=\s*([^\r\n]+?)\s*(,\s*(\r?\n|\w+\s*=)|\r?\n|\}})") is { Success: true } match ? match.Groups[1].Value : null;

    /// <summary>The English labels an expression can produce: its translated keys, else its string literals.</summary>
    private static IEnumerable<string> Labels(string expression)
    {
        var keys = Regex.Matches(expression, @"\bT\(\s*""([^""]+)""").Select(key => I18n.T(key.Groups[1].Value)).ToList();
        return keys.Count > 0 ? keys : Regex.Matches(expression, @"""([^""]*)""").Select(literal => literal.Groups[1].Value);
    }

    /// <summary>
    /// GTK #738: Delete is the first focusable control in the offer, so it
    /// would take the focus and answer Enter itself. The focus starts on Use,
    /// or on Draw new when the saved picture cannot be shown — never on the
    /// answer that cannot be undone.
    /// </summary>
    private static void TheSavedSignatureOfferStartsOnUseOrDrawNew()
    {
        Equal(DialogButton.Primary, DialogDefaults.SavedSignatureFocus(canUse: true), "a usable signature");
        Equal(DialogButton.Secondary, DialogDefaults.SavedSignatureFocus(canUse: false), "no picture to use");
        Equal("Use", I18n.T("signature-use"), "Primary is Use");
        Equal("Draw new", I18n.T("signature-draw-new"), "Secondary is Draw new");
    }

    /// <summary>Opt-in UI smokes are test code, built only with their own targets.</summary>
    private static bool IsOutsideTheShipped(string relative) =>
        relative.StartsWith("bin" + Path.DirectorySeparatorChar, StringComparison.Ordinal)
        || relative.StartsWith("obj" + Path.DirectorySeparatorChar, StringComparison.Ordinal)
        || relative.StartsWith("Tests" + Path.DirectorySeparatorChar, StringComparison.Ordinal);

    /// <summary>Every <c>key = value</c> message of one locale file; multi-line values are skipped.</summary>
    private static Dictionary<string, string> Messages(string file)
    {
        var path = Path.Combine(Path.GetDirectoryName(ShellSources())!, "locales", file);
        var messages = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var line in File.ReadAllLines(path))
        {
            var match = Regex.Match(line, @"^([a-z0-9-]+) = (.+)$");
            if (match.Success) messages[match.Groups[1].Value] = match.Groups[2].Value.Trim();
        }
        return messages;
    }

    private static string ShellSources()
    {
        for (var directory = new DirectoryInfo(AppContext.BaseDirectory); directory is not null; directory = directory.Parent)
        {
            var candidate = Path.Combine(directory.FullName, "apps", "windows", "Pdf.Windows");
            if (File.Exists(Path.Combine(candidate, "Pdf.Windows.csproj"))) return candidate;
        }
        throw new DirectoryNotFoundException("apps/windows/Pdf.Windows was not found above the test binaries");
    }
}
