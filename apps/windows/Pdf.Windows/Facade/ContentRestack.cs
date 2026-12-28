namespace Pdf.Windows.Facade;

/// <summary>Where a selection goes in the order its page paints things.</summary>
public enum ContentRestack { Forward, Backward, ToFront, ToBack }

/// <summary>Why it cannot go there (pdf_edit::RestackRefusal).</summary>
public enum ContentRestackRefusal { NothingAbove, NothingBelow, AlreadyFront, AlreadyBack, InForm, MarkedContent, TextClip, SpacingOperator }

/// <summary>Why an annotation cannot go there (pdf_annotate::RestackRefusal).</summary>
public enum AnnotationRestackRefusal { NotFound, FromFile, NotPainted, Locked, NothingAbove, NothingBelow, AlreadyFront, AlreadyBack }

/// <summary>An annotation's restack: the refusal, with nothing recorded, or the new state.</summary>
public sealed record AnnotationRestacked(AnnotationRestackRefusal? Refusal, AnnotationState? State);
