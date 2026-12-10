namespace Pdf.Windows.Viewer;

/// <summary>One step bringing the rail's rows to a new page order: take the row at <see cref="Index"/> out, or put page <see cref="Page"/>'s row in there.</summary>
public readonly record struct RailRowEdit(bool Insert, int Index, uint Page);

/// <summary>
/// The fewest row removals and insertions that turn the rail's current page
/// order into a new one — so a page edit on a 1600-page document moves the
/// rows it touched instead of building 1600 new ones (GTK
/// <c>organize::grid::fill_grid</c> keeps its cards the same way).
/// </summary>
/// <remarks>
/// Rows are matched by <c>PageId</c>. The pages that keep their relative
/// order form the longest increasing run of their new positions; they stay
/// put, and only the rest are taken out and put back — two steps for a moved
/// page, wherever it went, where moving rows one place at a time would cost
/// one step per page it passed.
/// </remarks>
public static class RailRowOrder
{
    public static IReadOnlyList<RailRowEdit> Plan(IReadOnlyList<uint> current, IReadOnlyList<uint> target)
    {
        var wanted = new Dictionary<uint, int>(target.Count);
        for (var index = 0; index < target.Count; index++) wanted[target[index]] = index;

        // Survivors, in their current order, with where each must end up.
        var survivors = new List<int>();
        for (var index = 0; index < current.Count; index++)
            if (wanted.ContainsKey(current[index])) survivors.Add(index);
        var stays = new HashSet<int>(LongestIncreasingRun(survivors, index => wanted[current[index]]));

        var edits = new List<RailRowEdit>();
        var rows = current.ToList();
        for (var index = current.Count - 1; index >= 0; index--)
        {
            if (stays.Contains(index)) continue;
            edits.Add(new RailRowEdit(Insert: false, index, current[index]));
            rows.RemoveAt(index);
        }
        // What is left is in target order; fill in around it.
        for (var index = 0; index < target.Count; index++)
        {
            if (index < rows.Count && rows[index] == target[index]) continue;
            edits.Add(new RailRowEdit(Insert: true, index, target[index]));
            rows.Insert(index, target[index]);
        }
        return edits;
    }

    /// <summary>The items of <paramref name="items"/> whose <paramref name="key"/> forms the longest strictly increasing run, in O(n log n).</summary>
    private static IEnumerable<int> LongestIncreasingRun(IReadOnlyList<int> items, Func<int, int> key)
    {
        var tails = new List<int>();          // index into items of the smallest tail of each run length
        var previous = new int[items.Count];  // the item before each one in its run
        for (var i = 0; i < items.Count; i++)
        {
            int low = 0, high = tails.Count;
            while (low < high)
            {
                var middle = (low + high) / 2;
                if (key(items[tails[middle]]) < key(items[i])) low = middle + 1; else high = middle;
            }
            previous[i] = low > 0 ? tails[low - 1] : -1;
            if (low == tails.Count) tails.Add(i); else tails[low] = i;
        }
        var run = new List<int>(tails.Count);
        for (var i = tails.Count > 0 ? tails[^1] : -1; i >= 0; i = previous[i]) run.Add(items[i]);
        return run;
    }
}
