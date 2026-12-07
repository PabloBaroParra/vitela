package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.PageRotation
import dev.vitela.pdf.core.PageSize
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The handles a picked image or shape, or a field armed for a move, shows: which part a finger grabs and where a corner drag leaves the box. */
class PageHandlesTest {
    private val box = AnnotationRect(10.0, 20.0, 30.0, 30.0)
    private val page = PageSize(100.0, 200.0)

    @Test
    fun aCornerHandleResizesFromThatCorner() {
        assertEquals(DragMode.Resize(HandleCorner.TopRight), boxDragModeAt(box, AnnotationPoint(43.0, 48.0), reach = 5.0))
        assertEquals(DragMode.Resize(HandleCorner.BottomLeft), boxDragModeAt(box, AnnotationPoint(8.0, 22.0), reach = 5.0))
    }

    @Test
    fun theBodyMovesAndSoDoesAFingerJustOffItsEdge() {
        assertEquals(DragMode.Move, boxDragModeAt(box, AnnotationPoint(25.0, 35.0), reach = 5.0))
        assertEquals(DragMode.Move, boxDragModeAt(box, AnnotationPoint(25.0, 53.0), reach = 5.0))
    }

    @Test
    fun aFingerFarFromTheBoxGrabsNothing() {
        assertNull(boxDragModeAt(box, AnnotationPoint(80.0, 150.0), reach = 5.0))
    }

    @Test
    fun onAQuarterTurnedPageTheHandleUnderTheFingerIsStillThatCorner() {
        // Turned a quarter, the page is drawn 200 wide by 100 tall: the PDF top-right corner is no longer top-right on screen.
        val turned = PageSize(200.0, 100.0, PageRotation.Clockwise90)
        val placement = PagePlacement(turned, scale = 2.0)
        val corner = placement.placePoint(AnnotationPoint(box.x + box.width, box.y + box.height))
        val touched = placement.pointToPdf(corner.x + 3.0, corner.y - 3.0)

        assertEquals(DragMode.Resize(HandleCorner.TopRight), boxDragModeAt(box, touched, reach = 5.0))
    }

    @Test
    fun aCornerDragKeepsTheOppositeCornerWhereItWas() {
        assertEquals(AnnotationRect(10.0, 20.0, 50.0, 60.0), cornerResizedRect(box, HandleCorner.TopRight, AnnotationPoint(60.0, 80.0), page))
        assertEquals(AnnotationRect(0.0, 20.0, 40.0, 50.0), cornerResizedRect(box, HandleCorner.TopLeft, AnnotationPoint(0.0, 70.0), page))
    }

    @Test
    fun aCornerDragNeverShrinksTheBoxBelowAGrabbableSize() {
        val squeezed = cornerResizedRect(box, HandleCorner.TopRight, AnnotationPoint(11.0, 21.0), page)

        assertEquals(MIN_HANDLE_SIZE_PT, squeezed.width, 0.0)
        assertEquals(MIN_HANDLE_SIZE_PT, squeezed.height, 0.0)
    }

    @Test
    fun theFingerIsKeptOnThePage() {
        assertEquals(AnnotationRect(10.0, 20.0, 90.0, 180.0), cornerResizedRect(box, HandleCorner.TopRight, AnnotationPoint(150.0, 900.0), page))
        assertEquals(AnnotationRect(0.0, 0.0, 40.0, 50.0), cornerResizedRect(box, HandleCorner.BottomLeft, AnnotationPoint(-30.0, -30.0), page))
    }

    @Test
    fun aQuarterTurnedPageIsKeptInTheSpaceItsBoxesLiveIn() {
        // Drawn 200 wide by 100 tall, its boxes are measured on the unturned 100 by 200.
        val turned = PageSize(200.0, 100.0, PageRotation.Clockwise90)

        assertEquals(AnnotationRect(10.0, 20.0, 90.0, 180.0), cornerResizedRect(box, HandleCorner.TopRight, AnnotationPoint(500.0, 500.0), turned))
    }

    @Test
    fun aRuleStaysFlatWhicheverWayItsCornerIsPulled() {
        val rule = AnnotationRect(10.0, 80.0, 60.0, 0.0)

        assertEquals(AnnotationRect(10.0, 80.0, 80.0, 0.0), cornerResizedRect(rule, HandleCorner.TopRight, AnnotationPoint(90.0, 120.0), page))
    }

    @Test
    fun aDraggedBoxMovesByTheFingersTravelOrResizesFromItsCorner() {
        val from = AnnotationPoint(20.0, 30.0)
        val to = AnnotationPoint(35.0, 10.0)

        assertEquals(AnnotationRect(25.0, 0.0, 30.0, 30.0), boxDraggedRect(box, DragMode.Move, from, to, page))
        assertEquals(AnnotationRect(10.0, 10.0, 25.0, 40.0), boxDraggedRect(box, DragMode.Resize(HandleCorner.BottomRight), from, to, page))
    }

    @Test
    fun theMiddleOfASmallBoxMovesItInsteadOfResizingFromACorner() {
        // A 24-point image with a 24-point reach: every point of it is within reach of some corner.
        val small = AnnotationRect(10.0, 20.0, 24.0, 24.0)

        assertEquals(DragMode.Move, boxDragModeAt(small, AnnotationPoint(22.0, 32.0), reach = 24.0))
        assertEquals("a quarter in from the corner is still the body", DragMode.Move, boxDragModeAt(small, AnnotationPoint(18.0, 38.0), reach = 24.0))
    }

    @Test
    fun aSmallBoxsCornerIsGrabbedInItsOwnQuarterAndAllAroundItOutside() {
        val small = AnnotationRect(10.0, 20.0, 24.0, 24.0)

        assertEquals(DragMode.Resize(HandleCorner.TopRight), boxDragModeAt(small, AnnotationPoint(30.0, 40.0), reach = 24.0))
        assertEquals("outside, the full reach", DragMode.Resize(HandleCorner.TopRight), boxDragModeAt(small, AnnotationPoint(50.0, 60.0), reach = 24.0))
        assertEquals(DragMode.Resize(HandleCorner.BottomLeft), boxDragModeAt(small, AnnotationPoint(-5.0, 5.0), reach = 24.0))
    }

    @Test
    fun aRulesEndsAreGrabbedAboveAndBelowItAndItsMiddleMovesIt() {
        val rule = AnnotationRect(10.0, 80.0, 60.0, 0.0)

        assertEquals(DragMode.Move, boxDragModeAt(rule, AnnotationPoint(40.0, 82.0), reach = 5.0))
        assertEquals(DragMode.Resize(HandleCorner.TopRight), boxDragModeAt(rule, AnnotationPoint(69.0, 83.0), reach = 5.0))
        assertEquals(DragMode.Resize(HandleCorner.BottomRight), boxDragModeAt(rule, AnnotationPoint(69.0, 77.0), reach = 5.0))
    }

    @Test
    fun aCornerPulledPastTheOppositeOneStopsAtTheSmallestSizeWithoutFlipping() {
        assertEquals(AnnotationRect(10.0, 20.0, MIN_HANDLE_SIZE_PT, MIN_HANDLE_SIZE_PT), cornerResizedRect(box, HandleCorner.TopRight, AnnotationPoint(0.0, 0.0), page))
        assertEquals(AnnotationRect(40.0 - MIN_HANDLE_SIZE_PT, 20.0, MIN_HANDLE_SIZE_PT, 45.0), cornerResizedRect(box, HandleCorner.TopLeft, AnnotationPoint(80.0, 65.0), page))
    }

    @Test
    fun knobsSitOutsideTheBoxSoAThinOneStaysVisible() {
        // A 22-point field drawn 44 px tall, with 22 px knobs: at its corners they would cover it.
        val field = AnnotationRect(10.0, 20.0, 100.0, 22.0)
        val placement = PagePlacement(page, scale = 2.0)
        val placed = placement.placeRect(field)

        knobCentres(field, placement, radiusPx = 11.0).forEach { (_, centre) ->
            val outsideX = centre.x <= placed.left - 11.0 + 1e-9 || centre.x >= placed.left + placed.width + 11.0 - 1e-9
            val outsideY = centre.y <= placed.top - 11.0 + 1e-9 || centre.y >= placed.top + placed.height + 11.0 - 1e-9
            assertEquals("a knob clears the box on both axes", true, outsideX && outsideY)
        }
    }

    @Test
    fun onATurnedPageEachKnobStillSitsOutsideItsOwnCorner() {
        val turned = PageSize(200.0, 100.0, PageRotation.Clockwise90)
        val placement = PagePlacement(turned, scale = 2.0)
        val placed = placement.placeRect(box)
        val centreX = placed.left + placed.width / 2
        val centreY = placed.top + placed.height / 2

        knobCentres(box, placement, radiusPx = 11.0).forEach { (corner, knob) ->
            val at = placement.placePoint(cornerPoint(box, corner))
            assertEquals(Math.signum(at.x - centreX), Math.signum(knob.x - at.x), 0.0)
            assertEquals(Math.signum(at.y - centreY), Math.signum(knob.y - at.y), 0.0)
        }
    }
}
