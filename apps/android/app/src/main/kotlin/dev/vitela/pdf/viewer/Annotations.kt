package dev.vitela.pdf.viewer

import dev.vitela.pdf.R
import dev.vitela.pdf.core.Annotation
import dev.vitela.pdf.core.AnnotationColor
import dev.vitela.pdf.core.AnnotationKind
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.text.UiText

internal val DEFAULT_ANNOTATION_COLOR = AnnotationColor(255, 220, 0)
internal const val MIN_RECT_PT = 4.0
private const val RULE_HEIGHT_PT = 2.0
private const val GROW_FACTOR = 1.25
internal const val HANDLE_REACH_DP = 24.0

enum class AnnotationTool(val kind: AnnotationKind) {
    Pointer(AnnotationKind.Highlight), Highlight(AnnotationKind.Highlight), Underline(AnnotationKind.Underline),
    Strikeout(AnnotationKind.Strikeout), Ink(AnnotationKind.Ink), Shape(AnnotationKind.Shape),
    TextNote(AnnotationKind.TextNote), Stamp(AnnotationKind.Stamp), FreeText(AnnotationKind.FreeText),
}

/** Where a Note will go once its text is entered: the page and the rectangle the tap or drag chose. */
data class NotePlacement(val pageIndex: Int, val rect: AnnotationRect)

/** What **Read note** shows: a snapshot of the note's page and its core-owned text. */
data class NoteReading(val pageIndex: Int, val contents: String, val author: String? = null, val date: String? = null)

internal val NOTE_PLACEMENT_CANCELED: UiText = UiText.Resource(R.string.status_annotation_note_cancelled)

/**
 * The **Resize** dialog: a snapshot of the selected annotation's [rect] as it
 * opened, and the [width] and [height] the reader typed, kept with the [error]
 * after a refusal. The snapshot is what a resize must still find, or it would
 * overwrite a change that landed while the dialog waited.
 */
data class AnnotationResizer(
    val id: Long,
    val pageIndex: Int,
    val rect: AnnotationRect,
    val width: String = pointsText(rect.width),
    val height: String = pointsText(rect.height),
    val error: UiText? = null,
)

// Wording follows the Windows shell's.
internal val ANNOTATION_RESIZED: UiText = UiText.Resource(R.string.status_annotation_resized)
internal val ANNOTATION_SIZE_UNCHANGED: UiText = UiText.Resource(R.string.status_annotation_size_unchanged)
internal val ANNOTATION_SIZE_INVALID: UiText = UiText.Resource(R.string.error_annotation_size_invalid)
internal val ANNOTATION_CHANGED: UiText = UiText.Resource(R.string.status_annotation_changed_resize)

/** [rect] at [width] by [height] points, its PDF-space origin (bottom-left) kept, like **Grow**; null unless both are finite and positive. */
internal fun sizedAnnotationRect(rect: AnnotationRect, width: Double, height: Double): AnnotationRect? =
    if (!width.isFinite() || !height.isFinite() || width <= 0.0 || height <= 0.0) null else rect.copy(width = width, height = height)

/**
 * The **Move to** dialog: a snapshot of the selected [annotation] and its
 * [bounds] as it opened, and the [x] and [y] the reader typed, kept with the
 * [error] after a refusal. The whole annotation is the snapshot — a move must
 * still find it unchanged, or the offset would land on a different geometry.
 */
data class AnnotationPositioner(
    val annotation: Annotation,
    val bounds: AnnotationRect,
    val x: String = pointsText(bounds.x),
    val y: String = pointsText(bounds.y),
    val error: UiText? = null,
)

// Wording follows the Windows shell's.
internal val ANNOTATION_MOVED: UiText = UiText.Resource(R.string.status_annotation_moved)
internal val ANNOTATION_POSITION_UNCHANGED: UiText = UiText.Resource(R.string.status_annotation_position_unchanged)
internal val ANNOTATION_POSITION_INVALID: UiText = UiText.Resource(R.string.error_annotation_position_invalid)
internal val ANNOTATION_POSITION_CHANGED: UiText = UiText.Resource(R.string.status_annotation_changed_move)

/**
 * The [AnnotationEdit.Move] offset that puts [bounds]' bottom-left corner at
 * ([x], [y]); null unless both and the offset itself are finite. Zero and
 * negative coordinates are fine: an annotation may sit off the page.
 */
internal fun positionOffset(bounds: AnnotationRect, x: Double, y: Double): AnnotationPoint? {
    val dx = x - bounds.x
    val dy = y - bounds.y
    return if (x.isFinite() && y.isFinite() && dx.isFinite() && dy.isFinite()) AnnotationPoint(dx, dy) else null
}

enum class HandleCorner { BottomLeft, BottomRight, TopLeft, TopRight }
sealed interface DragMode { data object Move : DragMode; data class Resize(val corner: HandleCorner) : DragMode }
internal data class AnnotationControls(
    val canCreate: Boolean, val canMove: Boolean, val canResize: Boolean, val canRestyle: Boolean,
    val canGrow: Boolean,
) {
    companion object { val disabled = AnnotationControls(false, false, false, false, false) }
}

internal fun placementAnnotation(tool: AnnotationTool, pageIndex: Int, origin: AnnotationPoint, current: AnnotationPoint, points: List<AnnotationPoint> = emptyList()): Annotation {
    val rect = AnnotationRect(
        minOf(origin.x, current.x),
        if (tool == AnnotationTool.Underline || tool == AnnotationTool.Strikeout) origin.y else minOf(origin.y, current.y),
        maxOf(MIN_RECT_PT, kotlin.math.abs(current.x - origin.x)),
        if (tool == AnnotationTool.Underline || tool == AnnotationTool.Strikeout) RULE_HEIGHT_PT else maxOf(MIN_RECT_PT, kotlin.math.abs(current.y - origin.y)),
    )
    return Annotation(0, pageIndex, tool.kind, if (tool == AnnotationTool.Ink) null else rect, if (tool == AnnotationTool.TextNote || tool == AnnotationTool.Stamp) null else DEFAULT_ANNOTATION_COLOR, points)
}

/**
 * Whether a gesture from [origin] to [current] went far enough to be a mark.
 * A tap, or a finger that only trembled, is not one: with a tool that stays
 * armed, every such touch would otherwise leave a speck on the page.
 */
internal fun isPlacementDrag(origin: AnnotationPoint, current: AnnotationPoint): Boolean =
    kotlin.math.hypot(current.x - origin.x, current.y - origin.y) >= MIN_RECT_PT

internal fun markupTextSelection(tool: AnnotationTool, selection: TextSelection): List<Annotation> =
    if (tool !in setOf(AnnotationTool.Highlight, AnnotationTool.Underline, AnnotationTool.Strikeout)) emptyList() else selection.rects.map {
        Annotation(0, selection.pageIndex, tool.kind, AnnotationRect(it.x, it.y, it.width, it.height), DEFAULT_ANNOTATION_COLOR)
    }

internal val Annotation.bounds: AnnotationRect?
    get() = rect ?: points.takeIf { it.isNotEmpty() }?.let { stroke ->
        val minX = stroke.minOf { it.x }; val maxX = stroke.maxOf { it.x }
        val minY = stroke.minOf { it.y }; val maxY = stroke.maxOf { it.y }
        AnnotationRect(minX, minY, maxX - minX, maxY - minY)
    }

internal val Annotation.supportsResize get() = rect != null
internal val Annotation.supportsRestyle get() = kind in setOf(AnnotationKind.Highlight, AnnotationKind.Underline, AnnotationKind.Strikeout, AnnotationKind.Ink, AnnotationKind.Shape)

internal fun handleReachPoints(screenReachDp: Double, density: Double, pageScale: Double): Double =
    screenReachDp * density / pageScale

/**
 * How far off an item, in dp, a tap still selects it and a drag still grabs
 * it: a finger is wider than an outline. A third of [HANDLE_REACH_DP].
 */
internal const val HIT_SLOP_DP = 8.0

/** [HIT_SLOP_DP] in page points, for a page whose handle reach is [reach] points. */
internal fun hitSlop(reach: Double): Double = reach * HIT_SLOP_DP / HANDLE_REACH_DP

/**
 * The topmost annotation of page [pageIndex] under [point] or, when none is,
 * the topmost within [slop] points of it: one under the finger wins over one
 * only near it.
 */
internal fun annotationAt(annotations: List<Annotation>, pageIndex: Int, point: AnnotationPoint, slop: Double = 0.0): Annotation? {
    val onPage = annotations.filter { it.pageIndex == pageIndex && it.bounds != null }
    return onPage.lastOrNull { outside(it.bounds!!, point) == 0.0 }
        ?: onPage.lastOrNull { outside(it.bounds!!, point) <= slop }
}

/**
 * What a finger down at [point] does to the selected [annotation]: a corner's
 * handle resizes it ([cornerHandleAt]); the body, or a [hitSlop] around it,
 * moves it.
 */
internal fun dragModeAt(annotation: Annotation, point: AnnotationPoint, reach: Double): DragMode? {
    val rect = annotation.bounds ?: return null
    if (annotation.supportsResize) cornerHandleAt(rect, point, reach)?.let { return DragMode.Resize(it) }
    return if (outside(rect, point) <= hitSlop(reach)) DragMode.Move else null
}

/**
 * The corner of [rect] whose handle a finger at [point] is on. Outside the
 * box a handle reaches [reach] points out on both axes, where its knob is
 * drawn; inside, only a quarter of the box's side in, at most [reach] — so the
 * middle of a box smaller than two reaches is still its body, to move, and
 * not a corner to resize. A flat side has no inside: a rule's ends are
 * grabbed above and below it.
 */
internal fun cornerHandleAt(rect: AnnotationRect, point: AnnotationPoint, reach: Double): HandleCorner? =
    HandleCorner.entries.firstOrNull { corner ->
        val at = cornerPoint(rect, corner)
        val (inX, inY) = inward(corner)
        val alongX = (point.x - at.x) * inX
        val alongY = (point.y - at.y) * inY
        alongX in -reach..minOf(reach, rect.width / 4) && alongY in -reach..minOf(reach, rect.height / 4)
    }

/**
 * [rect] with its [corner] dragged to [point] and the opposite corner
 * anchored. The corner never crosses the anchor: pulled past it, the box
 * stops at [minWidth] by [minHeight] instead of flipping over.
 */
internal fun resizedRect(rect: AnnotationRect, corner: HandleCorner, point: AnnotationPoint, minWidth: Double = MIN_RECT_PT, minHeight: Double = MIN_RECT_PT): AnnotationRect {
    val anchor = cornerPoint(rect, opposite(corner))
    val (inX, inY) = inward(corner)
    // Outward is against inward: the side of the anchor the corner stays on.
    val width = maxOf(minWidth, (anchor.x - point.x) * inX)
    val height = maxOf(minHeight, (anchor.y - point.y) * inY)
    return AnnotationRect(if (inX > 0) anchor.x - width else anchor.x, if (inY > 0) anchor.y - height else anchor.y, width, height)
}

/** Which way is into the box from [corner], on each axis: +1 toward larger x or y, in PDF space. */
private fun inward(corner: HandleCorner): Pair<Double, Double> = when (corner) {
    HandleCorner.BottomLeft -> 1.0 to 1.0
    HandleCorner.BottomRight -> -1.0 to 1.0
    HandleCorner.TopLeft -> 1.0 to -1.0
    HandleCorner.TopRight -> -1.0 to -1.0
}

/** How far [point] lies outside [rect], in points; zero on or in it. */
private fun outside(rect: AnnotationRect, point: AnnotationPoint): Double {
    val dx = maxOf(rect.x - point.x, point.x - (rect.x + rect.width), 0.0)
    val dy = maxOf(rect.y - point.y, point.y - (rect.y + rect.height), 0.0)
    return kotlin.math.hypot(dx, dy)
}

/** [resizedRect] for [annotation]'s own floor: a text box may not shrink below the core's one-line minimum. */
internal fun annotationResizedRect(annotation: Annotation, corner: HandleCorner, point: AnnotationPoint): AnnotationRect? {
    val rect = annotation.rect ?: return null
    return if (annotation.kind == AnnotationKind.FreeText) resizedRect(rect, corner, point, FREE_TEXT_MIN_WIDTH_PT, FREE_TEXT_MIN_HEIGHT_PT) else resizedRect(rect, corner, point)
}

internal fun grownRect(rect: AnnotationRect) = rect.copy(width = rect.width * GROW_FACTOR, height = rect.height * GROW_FACTOR)
internal fun movedRect(rect: AnnotationRect?, dx: Double, dy: Double): AnnotationRect? = rect?.copy(x = rect.x + dx, y = rect.y + dy)

/** Preview of [Annotation] shifted by (dx, dy) — mirrors what a committed [AnnotationEdit.Move] produces, for drawing a live drag preview before the edit is applied. */
internal fun Annotation.translated(dx: Double, dy: Double): Annotation =
    copy(rect = movedRect(rect, dx, dy), points = points.map { AnnotationPoint(it.x + dx, it.y + dy) })
internal fun annotationControls(editingAllowed: Boolean, selected: Annotation?): AnnotationControls =
    if (!editingAllowed) AnnotationControls.disabled else AnnotationControls(true, selected != null, selected?.supportsResize == true, selected?.supportsRestyle == true, selected?.supportsResize == true)

internal fun cornerPoint(rect: AnnotationRect, corner: HandleCorner) = when (corner) {
    HandleCorner.BottomLeft -> AnnotationPoint(rect.x, rect.y)
    HandleCorner.BottomRight -> AnnotationPoint(rect.x + rect.width, rect.y)
    HandleCorner.TopLeft -> AnnotationPoint(rect.x, rect.y + rect.height)
    HandleCorner.TopRight -> AnnotationPoint(rect.x + rect.width, rect.y + rect.height)
}
private fun opposite(corner: HandleCorner) = when (corner) {
    HandleCorner.BottomLeft -> HandleCorner.TopRight; HandleCorner.BottomRight -> HandleCorner.TopLeft
    HandleCorner.TopLeft -> HandleCorner.BottomRight; HandleCorner.TopRight -> HandleCorner.BottomLeft
}
