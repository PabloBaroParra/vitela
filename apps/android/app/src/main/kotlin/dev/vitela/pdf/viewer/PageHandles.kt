package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.PageSize

/**
 * How big a corner handle is drawn, in dp: a knob the eye finds at once. The
 * finger's target is larger — [HANDLE_REACH_DP] either side of the corner.
 */
internal const val HANDLE_KNOB_DP = 22.0

/** The smallest side a corner drag leaves a box with, in points: small enough for a checkbox, large enough to grab again. */
internal const val MIN_HANDLE_SIZE_PT = 8.0

/**
 * What a finger down at [point] does to a box at [rect] that shows handles —
 * a picked image or shape, a field armed for a move: on a corner's handle,
 * within [reach] points of it, it resizes from that corner; anywhere else on
 * the box, or within [reach] of it, it moves the box unless [bodyDrag] is
 * false; off it, nothing — the list's scroll. Corners first, since they sit on the box's edge.
 *
 * In page space, so a quarter-turned page needs nothing more: the corners a
 * turn moves on screen are the same four points.
 */
internal fun boxDragModeAt(rect: AnnotationRect, point: AnnotationPoint, reach: Double, bodyDrag: Boolean = true): DragMode? =
    cornerHandleAt(rect, point, reach)?.let(DragMode::Resize)
        ?: if (bodyDrag && grabs(rect, point, reach)) DragMode.Move else null

/**
 * The share of both the page's width and its height a box must reach to lose
 * its body drag. A scan is one image the size of the page, 90–100% of it even
 * with a scanner's margins; at 80% on both sides such a page is caught, while a
 * full-width banner, a column-wide photo or a half-page picture — short on one
 * side — keeps its drag.
 */
internal const val BODY_DRAG_MAX_FRACTION = 0.8

/**
 * Whether a finger on the body of a picked box at [rect] may move it. Not when
 * the box covers most of a page of [page] size — measured in the unrotated
 * space the rect lives in — since every drag over that page would move it and
 * none would scroll: its body drag is left to the list, its corners still
 * resize it, and "Edit…" → Move still moves it. With no size known, it may.
 */
internal fun bodyDragAllowed(rect: AnnotationRect, page: PageSize?): Boolean {
    val bounds = page?.unrotated ?: return true
    return rect.width < BODY_DRAG_MAX_FRACTION * bounds.widthPt || rect.height < BODY_DRAG_MAX_FRACTION * bounds.heightPt
}

/**
 * [rect] with its [corner] handle dragged to [point] and the opposite corner
 * anchored, as [resizedRect] does for an annotation. The finger is kept on a
 * page of [page] size — measured in the unrotated space the rect lives in —
 * so a corner cannot be pulled off it, though a box already hanging off keeps
 * its anchor where it is. A side no shorter than [minSize], unless it is flat
 * — a rule's height — which stays flat and in place.
 */
internal fun cornerResizedRect(rect: AnnotationRect, corner: HandleCorner, point: AnnotationPoint, page: PageSize?, minSize: Double = MIN_HANDLE_SIZE_PT): AnnotationRect {
    val bounds = page?.unrotated
    val to = if (bounds == null) point else AnnotationPoint(point.x.coerceIn(0.0, bounds.widthPt), point.y.coerceIn(0.0, bounds.heightPt))
    val flatWidth = rect.width <= 0.0
    val flatHeight = rect.height <= 0.0
    val resized = resizedRect(rect, corner, to, if (flatWidth) 0.0 else minSize, if (flatHeight) 0.0 else minSize)
    return AnnotationRect(
        if (flatWidth) rect.x else resized.x,
        if (flatHeight) rect.y else resized.y,
        if (flatWidth) 0.0 else resized.width,
        if (flatHeight) 0.0 else resized.height,
    )
}

/**
 * Where a drag in [mode] from [from] to [to] leaves a box now at [rect]: moved
 * by the finger's travel, or resized from a corner ([cornerResizedRect]). What
 * the page draws under the finger before the edit is sent.
 */
internal fun boxDraggedRect(rect: AnnotationRect, mode: DragMode, from: AnnotationPoint, to: AnnotationPoint, page: PageSize?): AnnotationRect = when (mode) {
    DragMode.Move -> rect.copy(x = rect.x + to.x - from.x, y = rect.y + to.y - from.y)
    is DragMode.Resize -> cornerResizedRect(rect, mode.corner, to, page)
}

/**
 * Where each corner's knob of [rect] is drawn on screen: [radiusPx] beyond
 * the corner on both axes, away from the box, so a knob never covers a thin
 * field or a bar — the box itself stays in sight. Outside the box is also
 * where [cornerHandleAt] grabs a corner with the full reach. Worked out
 * through [placement], so on a turned page each knob still sits outside the
 * corner it resizes.
 *
 * Except on an axis where that would put the knob's centre off the page as
 * drawn — a page-size scan, a box flush with an edge: there it is drawn
 * [radiusPx] inside the corner, where [cornerHandleAt] grabs it too.
 */
internal fun knobCentres(rect: AnnotationRect, placement: PagePlacement, radiusPx: Double): List<Pair<HandleCorner, AnnotationPoint>> {
    val drawnWidth = placement.page.widthPt * placement.scale
    val drawnHeight = placement.page.heightPt * placement.scale
    return HandleCorner.entries.map { corner ->
        val at = cornerPoint(rect, corner)
        val left = corner == HandleCorner.TopLeft || corner == HandleCorner.BottomLeft
        val top = corner == HandleCorner.TopLeft || corner == HandleCorner.TopRight
        // A point just outside the corner in PDF space, placed: which way "outside" points on screen.
        val beyond = placement.placePoint(AnnotationPoint(at.x + if (left) -1.0 else 1.0, at.y + if (top) 1.0 else -1.0))
        val placed = placement.placePoint(at)
        corner to AnnotationPoint(
            knobAxis(placed.x, radiusPx * kotlin.math.sign(beyond.x - placed.x), drawnWidth),
            knobAxis(placed.y, radiusPx * kotlin.math.sign(beyond.y - placed.y), drawnHeight),
        )
    }
}

/** [corner] moved [outward] when that stays on a page [drawn] long on this axis, else as far the other way. */
private fun knobAxis(corner: Double, outward: Double, drawn: Double): Double =
    (corner + outward).takeIf { it in 0.0..drawn } ?: (corner - outward)

/** Whether a box has room in it on both axes: what a resize may send for an image or a field. */
internal val AnnotationRect.hasArea: Boolean
    get() = width.isFinite() && height.isFinite() && width > 0.0 && height > 0.0
