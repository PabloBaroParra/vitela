using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>
/// What Align and Distribute count as one item: a text block, an image, a shape,
/// or a whole group, whatever it holds (GTK #940). Match size resizes only what
/// is in no group.
/// </summary>
internal sealed class ContentUnits
{
    private readonly ContentSelection _selection;
    private readonly AnnotationRect[] _boxes;
    /// <summary>The unit of each of <see cref="ContentSelection.Boxes"/>.</summary>
    private readonly int[] _unitOf;
    private readonly bool[] _loose;
    private readonly AnnotationRect[] _units;

    public ContentUnits(ContentSelection selection, IReadOnlyList<ContentSelection> groups)
    {
        _selection = selection;
        _boxes = [.. selection.Boxes];
        (_unitOf, _loose) = (new int[_boxes.Length], new bool[_boxes.Length]);
        if (groups.Count == 0)
        {
            for (var at = 0; at < _boxes.Length; at++) (_unitOf[at], _loose[at]) = (at, true);
            _units = _boxes;
            return;
        }
        // One pass: the position card asks this at every step of a drag, of as many items as a page has.
        Dictionary<(ContentHoverKind, ulong), int> groupOf = [];
        for (var group = 0; group < groups.Count; group++)
        {
            foreach (var run in groups[group].Blocks.SelectMany(block => block.Runs)) groupOf.TryAdd((ContentHoverKind.Text, run.Id), group);
            foreach (var image in groups[group].Images) groupOf.TryAdd((ContentHoverKind.Image, image.Id), group);
            foreach (var path in groups[group].Paths) groupOf.TryAdd((ContentHoverKind.Path, path.Id), group);
        }
        int? GroupOf(ContentHoverKind kind, ulong id) => groupOf.TryGetValue((kind, id), out var group) ? group : null;
        var items = selection.Blocks.Select(block => block.Runs.Select(run => GroupOf(ContentHoverKind.Text, run.Id)).FirstOrDefault(group => group is not null))
            .Concat(selection.Images.Select(image => GroupOf(ContentHoverKind.Image, image.Id)))
            .Concat(selection.Paths.Select(path => GroupOf(ContentHoverKind.Path, path.Id)));
        List<AnnotationRect> units = [];
        Dictionary<int, int> unitOfGroup = [];
        foreach (var (at, group) in items.Index())
        {
            _loose[at] = group is null;
            if (group is { } known && unitOfGroup.TryGetValue(known, out var unit)) units[unit] = Around(units[unit], _boxes[at]);
            else
            {
                unit = units.Count;
                units.Add(_boxes[at]);
                if (group is { } first) unitOfGroup[first] = unit;
            }
            _unitOf[at] = unit;
        }
        _units = [.. units];
    }

    public int Count => _units.Length;

    /// <summary>Whether the member at <paramref name="at"/> in <see cref="ContentSelection.Boxes"/> is in no group.</summary>
    public bool IsLoose(int at) => _loose[at];

    /// <summary>The boxes of the loose images and shapes: a text's size is its font's.</summary>
    public IEnumerable<AnnotationRect> Resizable => _boxes.Where((_, at) => at >= _selection.Blocks.Count && _loose[at]);

    /// <summary>
    /// Every member's box once <paramref name="arrange"/> placed the units, each
    /// member keeping its place in its unit; null when it moved none.
    /// </summary>
    public IReadOnlyList<AnnotationRect>? Placed(Func<IReadOnlyList<AnnotationRect>, IReadOnlyList<AnnotationRect>?> arrange) => arrange(_units) is not { } to ? null
        : [.. _boxes.Select((box, at) => (_unitOf[at], _loose[at]) is var (unit, loose) && loose ? to[unit]
            : box with { X = box.X + (to[unit].X - _units[unit].X), Y = box.Y + (to[unit].Y - _units[unit].Y) })];

    /// <summary>Why there is nothing to align though several items are selected: a group is one.</summary>
    public string? AlignRefusalKey => Count < 2 ? "group-align-needs-items" : null;

    public string? DistributeRefusalKey => Count < 3 ? "group-distribute-needs-items" : null;

    private static AnnotationRect Around(AnnotationRect one, AnnotationRect other)
    {
        var (left, bottom) = (Math.Min(one.X, other.X), Math.Min(one.Y, other.Y));
        return new(left, bottom, Math.Max(one.X + one.Width, other.X + other.Width) - left, Math.Max(one.Y + one.Height, other.Y + other.Height) - bottom);
    }
}
