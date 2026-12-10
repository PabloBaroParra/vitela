using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>What a mirrored page edit changed beyond the order: the pages now drawn at another angle.</summary>
public sealed record PageKeyChange(IReadOnlyList<ulong> Turned);

/// <summary>
/// The shell's own identity for each page, by position — what the thumbnail
/// cache is keyed on.
/// </summary>
/// <remarks>
/// <para>
/// The core mints a <c>PageId</c> per page, but pdf-ffi deliberately never
/// hands one out: every call on that boundary names a page by position. So
/// the shell mints its own keys and moves them the way the page edits it
/// asks for move the pages (<see cref="Apply"/>). A key lives as long as the
/// shell can follow its page; when it cannot — an undo or redo, which does
/// not say what it moved, an import, a refused edit — the caller resets.
/// </para>
/// <para>
/// Keys are never reused, not even across documents, so a picture cached
/// under one can never be handed to another page.
/// </para>
/// </remarks>
public sealed class PageKeys
{
    private readonly List<ulong> _keys = [];
    private ulong _next = 1;

    public int Count => _keys.Count;

    public ulong this[int position] => _keys[position];

    /// <summary>The key at <paramref name="position"/>, or null past either end.</summary>
    public ulong? At(int position) => position >= 0 && position < _keys.Count ? _keys[position] : null;

    public ulong[] ToArray() => [.. _keys];

    /// <summary>A fresh key for each of <paramref name="count"/> pages.</summary>
    public void Reset(int count)
    {
        _keys.Clear();
        Insert(0, count);
    }

    public void Insert(int index, int count)
    {
        _keys.InsertRange(index, Enumerable.Range(0, count).Select(_ => _next++));
    }

    public void Remove(int index, int count) => _keys.RemoveRange(index, count);

    /// <summary>Moves <paramref name="count"/> pages from <paramref name="from"/> so the first lands at <paramref name="to"/> — the core's <c>MovePages</c>.</summary>
    public void Move(int from, int count, int to)
    {
        var block = _keys.GetRange(from, count);
        _keys.RemoveRange(from, count);
        _keys.InsertRange(to, block);
    }

    /// <summary>
    /// Follows a page edit the core has just applied, resolving positions the
    /// way <see cref="PdfDocumentFacade.EditPagesAsync"/> does. Null, changing
    /// nothing, when the edit does not fit these keys: the caller resets.
    /// </summary>
    public PageKeyChange? Apply(PageEdit edit)
    {
        var plan = Plan(edit);
        if (plan is not { } step || step.Start < 0 || step.Count < 0 || step.Start + step.Count > _keys.Count) return null;
        switch (step.Kind)
        {
            case StepKind.Turn:
                return new PageKeyChange(_keys.GetRange(step.Start, step.Count));
            case StepKind.Remove:
                Remove(step.Start, step.Count);
                break;
            case StepKind.Insert:
                Insert(step.Start, 1);
                break;
            case StepKind.Move:
                if (step.To < 0 || step.To + step.Count > _keys.Count) return null;
                Move(step.Start, step.Count, step.To);
                break;
        }
        return new PageKeyChange([]);
    }

    private enum StepKind { Turn, Remove, Insert, Move }

    private readonly record struct Step(StepKind Kind, int Start, int Count, int To = 0);

    private Step? Plan(PageEdit edit) => edit switch
    {
        PageEdit.OrganizePage page => page.Action switch
        {
            DocumentBlockAction.Move => new Step(StepKind.Move, (int)page.Index, 1, (int)page.Target),
            DocumentBlockAction.Delete => new Step(StepKind.Remove, (int)page.Index, 1),
            _ => new Step(StepKind.Turn, (int)page.Index, 1),
        },
        PageEdit.Block block => PlanBlock(block),
        // An insert at the end is still inside the keys: it covers nothing.
        PageEdit.InsertBlank insert => new Step(StepKind.Insert, (int)insert.Index, 0),
        PageEdit.Rotate rotate => new Step(StepKind.Turn, (int)rotate.PageIndex, 1),
        PageEdit.RotateAll => new Step(StepKind.Turn, 0, _keys.Count),
        PageEdit.Remove remove => new Step(StepKind.Remove, (int)remove.PageIndex, 1),
        PageEdit.Move move => new Step(StepKind.Move, (int)move.From, 1, (int)move.To),
        _ => null,
    };

    /// <summary>A Documents-view block edit, resolved against the snapshot it was built from, as the facade resolves it.</summary>
    private Step? PlanBlock(PageEdit.Block edit)
    {
        var rows = edit.Snapshot.Blocks;
        if (edit.Position < 0 || edit.Position >= rows.Count || rows.Sum(row => (long)row.Count) != _keys.Count) return null;
        var block = rows[edit.Position];
        var (start, count) = ((int)block.Start, (int)block.Count);
        if (edit.Action != DocumentBlockAction.Move)
            return new Step(edit.Action == DocumentBlockAction.Delete ? StepKind.Remove : StepKind.Turn, start, count);
        var before = rows.Take(edit.Slot).Sum(row => (int)row.Count);
        return new Step(StepKind.Move, start, count, edit.Slot > edit.Position ? before - count : before);
    }
}
