package dev.vitela.pdf.viewer

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitTouchSlopOrCancellation
import androidx.compose.foundation.gestures.drag
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.dp
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.FormField
import dev.vitela.pdf.core.FormFieldKind

/** The handles' blue: the selected annotation's, a picked image's or shape's, a field armed for a move. */
internal val HANDLE_COLOR = Color(0xFF1A59D9)

/** A drag of a box that shows handles: what the finger grabbed, and where it went from and to, in PDF points. */
internal class BoxDrag(val mode: DragMode, val from: AnnotationPoint, val to: AnnotationPoint)

/**
 * Dragging a box that shows handles — a picked image or shape, a field armed
 * for a move: a finger that goes down on a corner's handle or on the box
 * ([boxDragModeAt]) and passes the touch slop drags it, reported live to
 * [onPreview], and lifting sends the whole drag to [onDrop] as one edit. A
 * touch anywhere else is left alone — the list's scroll, the page's tap. So
 * is one on the body when [bodyDrag] is false ([bodyDragAllowed]): no mode,
 * so the gesture ends before anything is consumed and the list scrolls.
 *
 * A finger held as long as a long-press takes is not claimed: in Edit content
 * that is the marquee's, as with [dragSelection]. Declared after the marquee
 * and the selection drag, so it sees the touch first. Not covered by the JVM
 * tests, which have no pointer input; the decisions are [boxDragModeAt] and
 * [boxDraggedRect].
 */
internal fun Modifier.dragHandles(
    box: AnnotationRect?,
    placement: PagePlacement,
    reach: Double,
    /** What owns the box — the picked item, the armed field — so a new owner restarts the detector with its [onDrop]. */
    key: Any?,
    /** Whether the body moves the box, or only its corners resize it. */
    bodyDrag: Boolean = true,
    onPreview: (BoxDrag?) -> Unit,
    onDrop: (BoxDrag) -> Unit,
): Modifier = pointerInput(box, placement, reach, key, bodyDrag) {
    if (box == null) return@pointerInput
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false)
        val from = placement.pointToPdf(down.position.x.toDouble(), down.position.y.toDouble())
        val mode = boxDragModeAt(box, from, reach, bodyDrag) ?: return@awaitEachGesture
        val slopChange = awaitTouchSlopOrCancellation(down.id) { change, _ ->
            if (change.uptimeMillis - down.uptimeMillis < viewConfiguration.longPressTimeoutMillis) change.consume()
        } ?: return@awaitEachGesture
        var current = BoxDrag(mode, from, placement.pointToPdf(slopChange.position.x.toDouble(), slopChange.position.y.toDouble()))
        onPreview(current)
        // Cleared even when the gesture is cut short, so no ghost of the box is left drawn.
        try {
            val completed = drag(slopChange.id) { change ->
                change.consume()
                current = BoxDrag(mode, from, placement.pointToPdf(change.position.x.toDouble(), change.position.y.toDouble()))
                onPreview(current)
            }
            onPreview(null)
            if (completed) onDrop(current)
        } finally {
            onPreview(null)
        }
    }
}

/** [rect]'s outline in [color] and a knob off each of its corners: what tells the reader the box can be dragged and resized. */
internal fun DrawScope.drawBoxHandles(rect: AnnotationRect, placement: PagePlacement, color: Color = HANDLE_COLOR) {
    val placed = placement.placeRect(rect)
    drawRect(color, Offset(placed.left.toFloat(), placed.top.toFloat()), Size(placed.width.toFloat(), placed.height.toFloat()), style = Stroke(2.dp.toPx()))
    drawCornerKnobs(rect, placement, color)
}

/**
 * A round knob, white with a coloured rim, just outside each corner of
 * [rect] ([knobCentres]) — sized in dp ([HANDLE_KNOB_DP]) so it is as easy to
 * see on any screen, and kept off the box so it never hides a thin one; inside
 * the corner where outside would leave the page. The
 * finger's target is wider still: [HANDLE_REACH_DP] out from the corner.
 */
internal fun DrawScope.drawCornerKnobs(rect: AnnotationRect, placement: PagePlacement, color: Color = HANDLE_COLOR) {
    val radius = (HANDLE_KNOB_DP / 2).dp.toPx()
    val corners = knobCentres(rect, placement, radius.toDouble()).map { (_, at) -> Offset(at.x.toFloat(), at.y.toFloat()) }
    val rim = 2.5.dp.toPx()
    corners.forEach { corner ->
        drawCircle(Color.Black.copy(alpha = 0.18f), radius + rim, corner + Offset(0f, 1.dp.toPx()))
        drawCircle(Color.White, radius, corner)
        drawCircle(color, radius - rim / 2, corner, style = Stroke(rim))
    }
}

/**
 * While the Form fields panel fills, a faint outline on every field of this
 * page a tap can fill or focus — each radio button by itself where the core
 * says where it is — and a strong one on the [focused] field, the row the panel
 * shows highlighted. A text field nobody may type into is left unmarked.
 */
internal fun DrawScope.drawFillableFields(fields: List<FormField>, focused: Long?, placement: PagePlacement) {
    fields.forEach { field ->
        if ((field.kind as? FormFieldKind.Text)?.readOnly == true) return@forEach
        val strong = field.id == focused
        val color = if (strong) HANDLE_COLOR else HANDLE_COLOR.copy(alpha = 0.45f)
        val stroke = Stroke((if (strong) 2.5 else 1.0).dp.toPx())
        val boxes = (field.kind as? FormFieldKind.RadioGroup)?.optionRects?.takeIf { it.isNotEmpty() } ?: listOf(field.rect)
        boxes.forEach { box ->
            val placed = placement.placeRect(box)
            drawRect(color, Offset(placed.left.toFloat(), placed.top.toFloat()), Size(placed.width.toFloat(), placed.height.toFloat()), style = stroke)
        }
    }
}
