namespace Pdf.Windows.Facade;

public enum DashPattern { Solid, Dashed, Dotted }

/// <summary>The line of a shape or an ink stroke; its width is in whole points, from 1.</summary>
public sealed record AnnotationStroke(byte WidthPt, DashPattern Dash);

/// <summary>
/// How an annotation is drawn, beside its colour. Text markup has no line of
/// its own, so its <see cref="Stroke"/> is null.
/// </summary>
public sealed record AnnotationStyle(byte OpacityPercent, AnnotationStroke? Stroke);
