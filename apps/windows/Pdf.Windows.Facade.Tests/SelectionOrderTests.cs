using Pdf.Windows.Facade;
using Pdf.Windows.Viewer;

/// <summary>The words and keys of Bring forward and its kin (GTK #935).</summary>
internal static class SelectionOrderTests
{
    public static Task RunAsync()
    {
        var ways = Enum.GetValues<ContentRestack>();
        var refusals = Enum.GetValues<ContentRestackRefusal>();
        Check(ways.Select(SelectionOrder.Shortcut).Distinct().Count() == ways.Length, "each way has a key of its own");
        Check(ways.Select(SelectionOrder.LabelKey).Concat(ways.Select(SelectionOrder.DoneKey)).Concat(refusals.Select(SelectionOrder.RefusalKey)).Distinct().Count() == 2 * ways.Length + refusals.Length, "no two share a text");

        Check(SelectionOrder.ShortcutLabel(ContentRestack.Forward, key => key == 221 ? ']' : '[') == "Ctrl+]", "US forward");
        Check(SelectionOrder.ShortcutLabel(ContentRestack.ToBack, key => key == 221 ? ']' : '[') == "Ctrl+Shift+[", "US to back");
        Check(SelectionOrder.ShortcutLabel(ContentRestack.Forward, key => key == 221 ? '\u00A1' : '\'') == "Ctrl+\u00A1", "a Spanish keyboard prints another character there");
        Check(SelectionOrder.ShortcutLabel(ContentRestack.Forward, _ => '\0') is null, "a key that prints nothing is not named");
        return Task.CompletedTask;
    }

    private static void Check(bool value, string message) { if (!value) throw new InvalidOperationException(message); }
}
