namespace Pdf.Windows.Facade;

/// <summary>What turns images and shapes over or round, as the reader sees it.</summary>
public enum ContentTransformKind { MirrorHorizontally, MirrorVertically, Turn }

/// <param name="Kind">What is done.</param>
/// <param name="Degrees">How far a turn goes, clockwise.</param>
public readonly record struct ContentTransform(ContentTransformKind Kind, double Degrees = 0);

/// <summary>Why a selection cannot be mirrored or turned: text in it, or what the core says of the rest (pdf_edit::TransformRefusal).</summary>
public enum ContentTransformRefusal { Text, DrawnAgain, Collapses, Unmeasured }
