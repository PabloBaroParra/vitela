namespace Pdf.Windows.Facade;

/// <summary>
/// What a change of a selection that may be refused did: refused, with nothing
/// recorded, or recorded as one undo step, with the ids the page has for the
/// members now.
/// </summary>
internal sealed record PdfCoreContentOutcome<TRefusal>(TRefusal? Refusal, IReadOnlyList<ulong> Runs, IReadOnlyList<ulong> Images, IReadOnlyList<ulong> Paths)
    where TRefusal : struct, Enum
{
    public static PdfCoreContentOutcome<TRefusal> Refused(TRefusal refusal) => new(refusal, [], [], []);
}

/// <summary>Such a change as the shell sees it: the refusal, or the new state and the members to select again.</summary>
public sealed class ContentChange<TRefusal> where TRefusal : struct, Enum
{
    private readonly PdfCoreContentOutcome<TRefusal> _outcome;

    internal ContentChange(PdfCoreContentOutcome<TRefusal> outcome, AnnotationState? state) => (_outcome, State) = (outcome, state);

    public TRefusal? Refusal => _outcome.Refusal;
    /// <summary>Null only when refused.</summary>
    public AnnotationState? State { get; }

    /// <summary>The changed members as <paramref name="content"/>, read after it, holds them.</summary>
    public ContentSelection Members(PageContent content) => ContentSelection.Named(content, _outcome.Runs, _outcome.Images, _outcome.Paths);
}
