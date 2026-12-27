using Pdf.Windows.Facade;

namespace Pdf.Windows.Viewer;

/// <summary>
/// What deleting several threads at once would do (GTK #910): those that
/// cannot go are kept and counted by reason, rather than refusing the rest.
/// </summary>
internal sealed record CommentRemoval(IReadOnlyList<CommentThread> Goes, int Locked, int Certified, int ReadOnly)
{
    public int Kept => Locked + Certified + ReadOnly;

    public static CommentRemoval Of(IEnumerable<CommentThread> threads)
    {
        List<CommentThread> goes = [];
        int locked = 0, certified = 0, readOnly = 0;
        foreach (var thread in threads)
        {
            if (thread.Root.AnnotationId is null) readOnly++;
            else if (thread.Locked) locked++;
            else if (thread.Certified) certified++;
            else goes.Add(thread);
        }
        return new(goes, locked, certified, readOnly);
    }
}
