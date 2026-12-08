package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.PdfDocument
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/**
 * Edit content picks an image or a shape with a tap instead of opening its
 * dialog: its handles are dragged — the body to move it, a corner to resize
 * it — each one undo step, and Edit… opens the dialog for everything else.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class ViewerViewModelContentPickTest {
    @get:Rule
    val dispatchers = ViewerDispatcherRule()

    // RetypableDocument's image 30 fills (10, 20)–(40, 50) on page 0; path 41 fills (60, 90)–(90, 110);
    // path 40 is a rule along y 80 from x 10 to 70; nothing is painted at (50, 180).
    private val onImage = AnnotationPoint(20.0, 30.0)
    private val onBox = AnnotationPoint(75.0, 100.0)
    private val clear = AnnotationPoint(50.0, 180.0)

    @Test
    fun aTapOnAnImagePicksItAndOpensNoDialog() = runTest {
        val viewModel = picked(RetypableDocument(), onImage)

        val mode = viewModel.state.value.contentEdit!!
        assertEquals(30L, (mode.picked as ContentTarget.Image).image.id)
        assertNull(mode.resizer)
        assertEquals(IMAGE_PICKED, viewModel.state.value.status)
    }

    @Test
    fun aPickedScanSaysOnlyItsCornersDrag() = runTest {
        val viewModel = dispatchers.viewModel(OrganizeQueueCore(RetypableDocument(scan = true)))
        viewModel.open("a.pdf", byteArrayOf(1))
        viewModel.state.first { it.documentId != 0L && !it.isLoading }
        advanceUntilIdle()
        viewModel.openContentEdit()
        viewModel.tapContent(1, AnnotationPoint(50.0, 30.0), reach = 0.0)
        advanceUntilIdle()

        assertEquals(31L, (viewModel.state.value.contentEdit!!.picked as ContentTarget.Image).image.id)
        assertEquals(LARGE_PICKED, viewModel.state.value.status)
    }

    @Test
    fun aLayoutShiftKeepsThePickHintButAScrollToAnotherPageReportsIt() = runTest {
        val viewModel = dispatchers.viewModel(OrganizeQueueCore(RetypableDocument(pages = 3)))
        viewModel.open("a.pdf", byteArrayOf(1))
        viewModel.state.first { it.documentId != 0L && !it.isLoading }
        advanceUntilIdle()
        val zoom = viewModel.state.value.zoomFactor
        val pages1to2 = ReaderPosition(first = 0, last = 1, current = 0, viewportWidthPx = 1000, zoomFactor = zoom, viewportHeightPx = 800)
        viewModel.onReaderPositionChanged(pages1to2)
        assertEquals(visibleRangeStatus(0, 1, 3), viewModel.state.value.status)
        viewModel.openContentEdit()
        viewModel.tapContent(0, onImage, reach = 0.0)
        advanceUntilIdle()
        assertEquals(IMAGE_PICKED, viewModel.state.value.status)

        // The chip row a pick adds shrinks the viewport: page 2 drops off the bottom, page 1 is still on top.
        viewModel.onReaderPositionChanged(pages1to2.copy(last = 0, viewportHeightPx = 752))
        assertEquals(IMAGE_PICKED, viewModel.state.value.status)

        viewModel.onReaderPositionChanged(pages1to2.copy(first = 1, last = 1, current = 1, viewportHeightPx = 752))
        assertEquals(visibleRangeStatus(1, 1, 3), viewModel.state.value.status)
    }

    @Test
    fun withNothingElseShowingThePageStatusFollowsAShrinkingRange() = runTest {
        val viewModel = dispatchers.viewModel(OrganizeQueueCore(RetypableDocument(pages = 3)))
        viewModel.open("a.pdf", byteArrayOf(1))
        viewModel.state.first { it.documentId != 0L && !it.isLoading }
        advanceUntilIdle()
        val pages1to2 = ReaderPosition(first = 0, last = 1, current = 0, viewportWidthPx = 1000, zoomFactor = viewModel.state.value.zoomFactor, viewportHeightPx = 800)
        viewModel.onReaderPositionChanged(pages1to2)

        viewModel.onReaderPositionChanged(pages1to2.copy(last = 0, viewportHeightPx = 752))
        assertEquals(visibleRangeStatus(0, 0, 3), viewModel.state.value.status)
    }

    @Test
    fun aTapOnAShapePicksItToo() = runTest {
        val viewModel = picked(RetypableDocument(), onBox)

        assertEquals(41L, (viewModel.state.value.contentEdit!!.picked as ContentTarget.Path).path.id)
        assertNull(viewModel.state.value.contentEdit!!.shaper)
    }

    @Test
    fun aTapOnNothingLetsGoOfThePick() = runTest {
        val viewModel = picked(RetypableDocument(), onImage)

        viewModel.tapContent(0, clear, reach = 0.0)
        advanceUntilIdle()

        assertNull(viewModel.state.value.contentEdit!!.picked)
        assertEquals(SELECTION_CLEARED, viewModel.state.value.status)
    }

    @Test
    fun editOpensTheDialogATapUsedToOpen() = runTest {
        val viewModel = picked(RetypableDocument(), onImage)

        viewModel.editPickedContent()

        val mode = viewModel.state.value.contentEdit!!
        assertEquals(30L, mode.resizer?.image?.id)
        assertNull("the dialog takes over from the handles", mode.picked)
    }

    @Test
    fun editOnAPickedShapeOpensItsDialog() = runTest {
        val viewModel = picked(RetypableDocument(), onBox)

        viewModel.editPickedContent()

        assertEquals(41L, viewModel.state.value.contentEdit!!.shaper?.path?.id)
    }

    @Test
    fun draggingTheBodyMovesItAsOneUndoStepAndThePickFollows() = runTest {
        val document = RetypableDocument()
        val viewModel = picked(document, onImage)

        viewModel.dragContent(0, DragMode.Move, onImage, AnnotationPoint(50.0, 100.0))
        advanceUntilIdle()

        val moved = AnnotationRect(40.0, 90.0, 30.0, 30.0)
        assertEquals(listOf(30L to moved), document.moves.map { (image, to) -> image.id to to })
        assertEquals(IMAGE_MOVED, viewModel.state.value.status)
        assertEquals("still picked, where it landed", moved, (viewModel.state.value.contentEdit!!.picked as ContentTarget.Image).image.bounds)

        viewModel.undoAnnotations()
        advanceUntilIdle()
        assertFalse("one undo took the whole drag back", viewModel.state.value.canUndoAnnotations)
        assertEquals(AnnotationRect(10.0, 20.0, 30.0, 30.0), viewModel.state.value.contentEdit!!.images[0]!!.single().bounds)
    }

    @Test
    fun draggingACornerResizesWithTheOppositeCornerAnchoredAsOneUndoStep() = runTest {
        val document = RetypableDocument()
        val viewModel = picked(document, onImage)

        // The bottom-right handle, (40, 20), pulled to (70, 5): the top-left corner, (10, 50), stays.
        viewModel.dragContent(0, DragMode.Resize(HandleCorner.BottomRight), AnnotationPoint(40.0, 20.0), AnnotationPoint(70.0, 5.0))
        advanceUntilIdle()

        val resized = AnnotationRect(10.0, 5.0, 60.0, 45.0)
        assertEquals(listOf(30L to resized), document.resizes.map { (image, to) -> image.id to to })
        assertEquals(IMAGE_RESIZED, viewModel.state.value.status)
        assertTrue(viewModel.state.value.canUndoAnnotations)
        assertEquals(resized, (viewModel.state.value.contentEdit!!.picked as ContentTarget.Image).image.bounds)

        viewModel.undoAnnotations()
        advanceUntilIdle()
        assertFalse(viewModel.state.value.canUndoAnnotations)
    }

    @Test
    fun undoingTheOnlyDragStillLeavesTheDocumentUnsaved() = runTest {
        // A recovered document opens dirty with nothing to undo: an undo must never call it clean.
        val viewModel = picked(RetypableDocument(), onImage)
        viewModel.dragContent(0, DragMode.Move, onImage, AnnotationPoint(50.0, 100.0))
        advanceUntilIdle()

        viewModel.undoAnnotations()
        advanceUntilIdle()

        assertFalse(viewModel.state.value.canUndoAnnotations)
        assertTrue(viewModel.state.value.isDirty)
    }

    @Test
    fun aCornerDragKeepsTheImageOnThePage() = runTest {
        val document = RetypableDocument()
        val viewModel = picked(document, onImage)

        viewModel.dragContent(0, DragMode.Resize(HandleCorner.TopRight), AnnotationPoint(40.0, 50.0), AnnotationPoint(300.0, 500.0))
        advanceUntilIdle()

        assertEquals(AnnotationRect(10.0, 20.0, 90.0, 180.0), document.resizes.single().second)
    }

    @Test
    fun aRulesCornerLengthensItAndItStaysFlat() = runTest {
        val document = RetypableDocument()
        val viewModel = picked(document, AnnotationPoint(30.0, 81.0))
        assertEquals(40L, (viewModel.state.value.contentEdit!!.picked as ContentTarget.Path).path.id)

        viewModel.dragContent(0, DragMode.Resize(HandleCorner.TopRight), AnnotationPoint(70.0, 80.0), AnnotationPoint(90.0, 95.0))
        advanceUntilIdle()

        assertEquals(listOf(40L to AnnotationRect(10.0, 80.0, 80.0, 0.0)), document.pathResizes.map { (path, to) -> path.id to to })
    }

    @Test
    fun draggingAShapesBodyMovesIt() = runTest {
        val document = RetypableDocument()
        val viewModel = picked(document, onBox)

        viewModel.dragContent(0, DragMode.Move, onBox, AnnotationPoint(65.0, 120.0))
        advanceUntilIdle()

        assertEquals(listOf(41L to AnnotationRect(50.0, 110.0, 30.0, 20.0)), document.pathMoves.map { (path, to) -> path.id to to })
    }

    @Test
    fun aSecondDragQueuedBeforeTheFirstLandsIsDroppedNotSentForTheOldBox() = runTest {
        val document = RetypableDocument()
        val viewModel = picked(document, onImage)

        viewModel.dragContent(0, DragMode.Move, onImage, AnnotationPoint(50.0, 100.0))
        viewModel.dragContent(0, DragMode.Move, onImage, AnnotationPoint(30.0, 60.0))
        advanceUntilIdle()

        assertEquals(1, document.moves.size)
    }

    @Test
    fun aDragOnAnotherPageMovesNothing() = runTest {
        val document = RetypableDocument()
        val viewModel = picked(document, onImage)

        viewModel.dragContent(1, DragMode.Move, onImage, clear)
        advanceUntilIdle()

        assertTrue(document.moves.isEmpty())
    }

    @Test
    fun aMarqueeSelectionTakesOverFromThePick() = runTest {
        val viewModel = picked(RetypableDocument(), onImage)

        viewModel.marqueeContent(0, AnnotationRect(0.0, 0.0, 100.0, 200.0))
        advanceUntilIdle()

        assertTrue(viewModel.state.value.contentEdit!!.selection != null)
        assertNull(viewModel.state.value.contentEdit!!.picked)
    }

    @Test
    fun clearingTheSelectionLetsGoOfThePick() = runTest {
        val viewModel = picked(RetypableDocument(), onImage)

        viewModel.clearSelection()

        assertNull(viewModel.state.value.contentEdit!!.picked)
    }

    @Test
    fun anUndoDropsThePickSinceItsItemMayHaveChanged() = runTest {
        val document = RetypableDocument()
        val viewModel = picked(document, onImage)
        viewModel.dragContent(0, DragMode.Move, onImage, AnnotationPoint(50.0, 100.0))
        advanceUntilIdle()

        viewModel.undoAnnotations()
        advanceUntilIdle()

        assertNull(viewModel.state.value.contentEdit!!.picked)
    }

    private suspend fun TestScope.picked(document: PdfDocument, at: AnnotationPoint): ViewerViewModel {
        val viewModel = dispatchers.viewModel(OrganizeQueueCore(document))
        viewModel.open("a.pdf", byteArrayOf(1))
        viewModel.state.first { it.documentId != 0L && !it.isLoading }
        advanceUntilIdle()
        viewModel.openContentEdit()
        viewModel.tapContent(0, at, reach = 0.0)
        advanceUntilIdle()
        return viewModel
    }
}
