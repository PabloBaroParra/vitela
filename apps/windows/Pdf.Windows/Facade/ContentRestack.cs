namespace Pdf.Windows.Facade;

/// <summary>Where a selection goes in the order its page paints things.</summary>
public enum ContentRestack { Forward, Backward, ToFront, ToBack }

/// <summary>Why it cannot go there (pdf_edit::RestackRefusal).</summary>
public enum ContentRestackRefusal { NothingAbove, NothingBelow, AlreadyFront, AlreadyBack, InForm, MarkedContent, TextClip, SpacingOperator }

/// <summary>Why an annotation cannot go there (pdf_annotate::RestackRefusal).</summary>
public enum AnnotationRestackRefusal { NotFound, FromFile, NotPainted, Locked, NothingAbove, NothingBelow, AlreadyFront, AlreadyBack }

/// <summary>An annotation's restack: the refusal, with nothing recorded, or the new state.</summary>
public sealed record AnnotationRestacked(AnnotationRestackRefusal? Refusal, AnnotationState? State);

/// <summary>
/// What a restack did: refused, with nothing recorded, or recorded as one undo
/// step, with the ids the page has for the members now.
/// </summary>
internal sealed record PdfCoreRestackOutcome(ContentRestackRefusal? Refusal, IReadOnlyList<ulong> Runs, IReadOnlyList<ulong> Images, IReadOnlyList<ulong> Paths)
{
    public static PdfCoreRestackOutcome Refused(ContentRestackRefusal refusal) => new(refusal, [], [], []);
}

/// <summary>A restack as the shell sees it: the refusal, or the new state and the members to select again.</summary>
public sealed class ContentRestacked
{
    private readonly PdfCoreRestackOutcome _outcome;

    internal ContentRestacked(PdfCoreRestackOutcome outcome, AnnotationState? state) => (_outcome, State) = (outcome, state);

    public ContentRestackRefusal? Refusal => _outcome.Refusal;
    /// <summary>Null only when refused.</summary>
    public AnnotationState? State { get; }

    /// <summary>The restacked members as <paramref name="content"/>, read after it, holds them.</summary>
    public ContentSelection Members(PageContent content) => ContentSelection.Named(content, _outcome.Runs, _outcome.Images, _outcome.Paths);
}
