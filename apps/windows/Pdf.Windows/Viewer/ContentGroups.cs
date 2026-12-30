using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

internal enum GroupAct { Group, Ungroup }

/// <summary>
/// Groups of page items (GTK #940): whatever takes one item of a group takes
/// the rest, and what Group and Ungroup are called, their keys, and why each
/// has nothing to do.
/// </summary>
internal static class ContentGroups
{
    /// <summary><paramref name="selection"/> with the rest of every group it touches.</summary>
    public static ContentSelection Whole(ContentSelection selection, IReadOnlyList<ContentSelection> groups) =>
        groups.Where(selection.Overlaps).Aggregate(selection, (whole, group) => whole.With(group));

    /// <summary><paramref name="items"/> with the rest of their group, or null when they are in none.</summary>
    public static ContentSelection? GroupOf(ContentSelection items, IReadOnlyList<ContentSelection> groups) =>
        groups.Any(items.Overlaps) ? Whole(items, groups) : null;

    /// <summary>What a SHIFT press on <paramref name="item"/> makes of <paramref name="selection"/>: groups go in and out whole.</summary>
    public static ContentSelection Toggled(ContentSelection selection, ContentSelection item, IReadOnlyList<ContentSelection> groups) =>
        Whole(selection, groups).Toggle(Whole(item, groups));

    /// <summary>The message saying why <paramref name="act"/> has nothing to do, or null when it has.</summary>
    public static string? RefusalKey(GroupAct act, ContentSelection selection, IReadOnlyList<ContentSelection> groups)
    {
        ContentSelection[] touched = [.. groups.Where(selection.Overlaps)];
        if (act == GroupAct.Ungroup) return touched.Length == 0 ? "group-nothing-grouped" : null;
        if (selection.Count < 2) return "group-needs-items";
        return touched is [var only] && only.Contains(selection) ? "group-already" : null;
    }

    public static ShellShortcut Shortcut(GroupAct act) => act == GroupAct.Group
        ? new("Group", "G", LabelKey(act), ShortcutModifiers.Control | ShortcutModifiers.Menu)
        : new("Ungroup", "G", LabelKey(act), ShortcutModifiers.Control | ShortcutModifiers.Menu | ShortcutModifiers.Shift);

    public static string LabelKey(GroupAct act) => act == GroupAct.Group ? "group-group" : "group-ungroup";

    public static string DoneKey(GroupAct act) => act == GroupAct.Group ? "group-grouped" : "group-ungrouped";
}
