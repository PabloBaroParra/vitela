package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.Annotation
import dev.vitela.pdf.core.AnnotationEdit
import dev.vitela.pdf.core.AnnotationKind
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** Dragging the selected annotation's handles: a corner resizes it and the body moves it, each one undo step. */
@OptIn(ExperimentalCoroutinesApi::class)
class ViewerViewModelAnnotationDragTest {
    @get:Rule
    val dispatchers = ViewerDispatcherRule()

    private val rect = AnnotationRect(40.0, 80.0, 100.0, 50.0)
    private val shape = Annotation(7, 0, AnnotationKind.Shape, rect, DEFAULT_ANNOTATION_COLOR)

    @Test
    fun aCornerDragResizesWithTheOppositeCornerAnchoredAsOneUndoStep() = runTest {
        val (viewModel, document) = selected()

        // The top-right handle, (140, 130), dragged 20 pt right and up.
        viewModel.handlePageGesture(0, AnnotationPoint(141.0, 129.0), AnnotationPoint(160.0, 150.0), emptyList(), 10.0)
        advanceUntilIdle()

        assertEquals(listOf(AnnotationEdit.Resize(7, AnnotationRect(40.0, 80.0, 120.0, 70.0))), document.edits)
        assertTrue(viewModel.state.value.canUndoAnnotations)

        viewModel.undoAnnotations()
        advanceUntilIdle()

        assertEquals("one undo takes the whole drag back", rect, viewModel.state.value.annotations.single().rect)
        assertFalse(viewModel.state.value.canUndoAnnotations)
    }

    @Test
    fun aBodyDragMovesItByTheFingersTravelAsOneUndoStep() = runTest {
        val (viewModel, document) = selected()

        viewModel.handlePageGesture(0, AnnotationPoint(90.0, 100.0), AnnotationPoint(100.0, 115.0), emptyList(), 10.0)
        advanceUntilIdle()

        assertEquals(listOf(AnnotationEdit.Move(7, 10.0, 15.0)), document.edits)

        viewModel.undoAnnotations()
        advanceUntilIdle()

        assertEquals(rect, viewModel.state.value.annotations.single().rect)
        assertFalse(viewModel.state.value.canUndoAnnotations)
    }

    @Test
    fun theHandlesAreGrabbableFromAFingerWidthAway() {
        // HANDLE_REACH_DP is the reach either side of a corner, so the target is twice as wide: at least 48 dp.
        assertTrue(2 * HANDLE_REACH_DP >= 48.0)
        assertTrue(HANDLE_KNOB_DP >= 20.0)
    }

    private suspend fun TestScope.selected(): Pair<ViewerViewModel, GestureDocument> {
        val document = GestureDocument(mutableListOf(shape))
        val viewModel = dispatchers.viewModel(OrganizeQueueCore(document))
        viewModel.open("a.pdf", byteArrayOf(1))
        viewModel.state.first { it.documentId != 0L && !it.isLoading }
        advanceUntilIdle()
        viewModel.selectAnnotation(0, AnnotationPoint(50.0, 90.0))
        assertEquals(7L, viewModel.state.value.selectedAnnotationId)
        return viewModel to document
    }
}
