package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.Annotation
import dev.vitela.pdf.core.AnnotationColor
import dev.vitela.pdf.core.AnnotationKind
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.TextRect
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AnnotationsTest {
    @Test
    fun placement_createsMarkupAndFreehandWithNormalizedPdfGeometry() {
        val highlight = placementAnnotation(AnnotationTool.Highlight, 4, AnnotationPoint(300.0, 400.0), AnnotationPoint(120.0, 340.0))
        val ink = placementAnnotation(AnnotationTool.Ink, 4, AnnotationPoint(10.0, 20.0), AnnotationPoint(30.0, 40.0), listOf(AnnotationPoint(10.0, 20.0), AnnotationPoint(30.0, 40.0)))
        assertEquals(AnnotationKind.Highlight, highlight.kind)
        assertEquals(AnnotationRect(120.0, 340.0, 180.0, 60.0), highlight.rect)
        assertEquals(AnnotationKind.Ink, ink.kind)
        assertEquals(2, ink.points.size)
    }

    @Test
    fun textSelection_createsOneMarkupPerLineAndClearsSelection() {
        val selection = TextSelection(2, listOf(TextRect(10.0, 20.0, 30.0, 8.0), TextRect(10.0, 8.0, 25.0, 8.0)), "two\nlines", 0, 9)
        val annotations = markupTextSelection(AnnotationTool.Underline, selection)
        assertEquals(2, annotations.size)
        assertTrue(annotations.all { it.kind == AnnotationKind.Underline && it.pageIndex == 2 })
    }

    @Test
    fun selectionAndResize_prioritizeHandlesAndNeverResizeInk() {
        val rectangle = Annotation(9, 0, AnnotationKind.Highlight, AnnotationRect(10.0, 20.0, 40.0, 30.0), DEFAULT_ANNOTATION_COLOR)
        val ink = Annotation(10, 0, AnnotationKind.Ink, null, DEFAULT_ANNOTATION_COLOR, listOf(AnnotationPoint(10.0, 20.0), AnnotationPoint(50.0, 50.0)))
        assertEquals(DragMode.Resize(HandleCorner.TopRight), dragModeAt(rectangle, AnnotationPoint(50.0, 50.0), 2.0))
        assertEquals(DragMode.Move, dragModeAt(ink, AnnotationPoint(50.0, 50.0), 2.0))
        assertEquals(AnnotationRect(10.0, 20.0, 50.0, 40.0), resizedRect(rectangle.rect!!, HandleCorner.TopRight, AnnotationPoint(60.0, 60.0)))
    }

    @Test
    fun growMoveAndRestyleOnlyApplyToSupportedSelection() {
        val annotation = Annotation(1, 0, AnnotationKind.Highlight, AnnotationRect(10.0, 20.0, 40.0, 30.0), DEFAULT_ANNOTATION_COLOR)
        assertEquals(AnnotationRect(10.0, 20.0, 50.0, 37.5), grownRect(annotation.rect!!))
        assertEquals(AnnotationRect(22.0, 32.0, 40.0, 30.0), movedRect(annotation.rect, 12.0, 12.0))
        assertTrue(annotation.supportsRestyle)
        assertFalse(Annotation(2, 0, AnnotationKind.TextNote, annotation.rect, null).supportsRestyle)
    }

    @Test
    fun controls_followPermissionAndSelection() {
        assertEquals(AnnotationControls.disabled, annotationControls(editingAllowed = false, selected = null))
        val selected = Annotation(1, 0, AnnotationKind.Highlight, AnnotationRect(0.0, 0.0, 4.0, 4.0), AnnotationColor(1, 2, 3))
        val controls = annotationControls(editingAllowed = true, selected)
        assertTrue(controls.canCreate && controls.canMove && controls.canResize && controls.canRestyle && controls.canGrow)
    }

    @Test
    fun hitReach_isScreenStableAcrossZoomLevels() {
        assertEquals(24.0, handleReachPoints(screenReachDp = 24.0, density = 1.0, pageScale = 1.0), 0.0)
        assertEquals(12.0, handleReachPoints(screenReachDp = 24.0, density = 1.0, pageScale = 2.0), 0.0)
    }

    @Test
    fun annotationAt_returnsTheTopmostMatchingAnnotation() {
        val bottom = Annotation(1, 0, AnnotationKind.Shape, AnnotationRect(0.0, 0.0, 10.0, 10.0), DEFAULT_ANNOTATION_COLOR)
        val top = Annotation(2, 0, AnnotationKind.TextNote, AnnotationRect(0.0, 0.0, 10.0, 10.0), null)
        assertEquals(top, annotationAt(listOf(bottom, top), 0, AnnotationPoint(5.0, 5.0)))
    }

    @Test
    fun placement_createsShapeAndTextNoteWithTheirCoreSupportedProperties() {
        val shape = placementAnnotation(AnnotationTool.Shape, 0, AnnotationPoint(10.0, 20.0), AnnotationPoint(30.0, 50.0))
        val note = placementAnnotation(AnnotationTool.TextNote, 0, AnnotationPoint(10.0, 20.0), AnnotationPoint(30.0, 50.0))

        assertEquals(AnnotationKind.Shape, shape.kind)
        assertEquals(DEFAULT_ANNOTATION_COLOR, shape.color)
        assertEquals(AnnotationKind.TextNote, note.kind)
        assertEquals(null, note.color)
    }

    @Test
    fun aTapJustOffAnAnnotationStillSelectsItWithinTheSlop() {
        val note = Annotation(3, 0, AnnotationKind.Highlight, AnnotationRect(10.0, 20.0, 40.0, 30.0), DEFAULT_ANNOTATION_COLOR)

        assertEquals(note, annotationAt(listOf(note), 0, AnnotationPoint(51.0, 30.0), slop = 3.0))
        assertEquals(null, annotationAt(listOf(note), 0, AnnotationPoint(55.0, 30.0), slop = 3.0))
    }

    @Test
    fun anAnnotationUnderTheTapWinsOverOneOnlyNearIt() {
        val under = Annotation(1, 0, AnnotationKind.Highlight, AnnotationRect(10.0, 20.0, 40.0, 30.0), DEFAULT_ANNOTATION_COLOR)
        val near = Annotation(2, 0, AnnotationKind.Highlight, AnnotationRect(52.0, 20.0, 40.0, 30.0), DEFAULT_ANNOTATION_COLOR)

        assertEquals(under, annotationAt(listOf(under, near), 0, AnnotationPoint(49.0, 30.0), slop = 3.0))
    }

    @Test
    fun aDragStartedJustOutsideTheSelectedOutlineStillMovesIt() {
        val rectangle = Annotation(9, 0, AnnotationKind.Highlight, AnnotationRect(10.0, 20.0, 100.0, 60.0), DEFAULT_ANNOTATION_COLOR)

        // Reach 24: the slop either side of the outline is a third of it.
        assertEquals(DragMode.Move, dragModeAt(rectangle, AnnotationPoint(60.0, 86.0), 24.0))
        assertEquals(null, dragModeAt(rectangle, AnnotationPoint(60.0, 95.0), 24.0))
    }

    @Test
    fun aResizeNeverFlipsPastTheAnchoredCorner() {
        val rect = AnnotationRect(10.0, 20.0, 40.0, 30.0)

        // The top-right corner pulled far past the bottom-left one stops at the smallest size.
        assertEquals(AnnotationRect(10.0, 20.0, MIN_RECT_PT, MIN_RECT_PT), resizedRect(rect, HandleCorner.TopRight, AnnotationPoint(-40.0, -40.0)))
        assertEquals(AnnotationRect(50.0 - MIN_RECT_PT, 50.0 - MIN_RECT_PT, MIN_RECT_PT, MIN_RECT_PT), resizedRect(rect, HandleCorner.BottomLeft, AnnotationPoint(90.0, 90.0)))
    }
}
