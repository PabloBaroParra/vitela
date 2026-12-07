package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.Annotation
import dev.vitela.pdf.core.AnnotationEdit
import dev.vitela.pdf.core.AnnotationKind
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.AnnotationSnapshot
import dev.vitela.pdf.core.PdfCoreResult
import dev.vitela.pdf.core.PdfDocument
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/**
 * A marking or drawing tool is used many times in a row, so it stays armed
 * until the reader puts it down; a placement is spent by its tap. Back and the
 * banner's Cancel put down whatever is armed and clear whatever is selected.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class ViewerViewModelArmedToolTest {
    @get:Rule
    val dispatchers = ViewerDispatcherRule()

    private val from = AnnotationPoint(10.0, 20.0)
    private val to = AnnotationPoint(40.0, 60.0)

    @Test
    fun aMarkingToolStaysArmedForTheNextMark() = runTest {
        for (tool in listOf(AnnotationTool.Highlight, AnnotationTool.Underline, AnnotationTool.Strikeout, AnnotationTool.Shape)) {
            val (viewModel, document) = opened()
            viewModel.setAnnotationTool(tool)
            viewModel.placeAnnotation(0, from, to)
            viewModel.placeAnnotation(1, from, to)
            advanceUntilIdle()

            assertEquals(tool, viewModel.state.value.activeAnnotationTool)
            assertEquals(listOf(tool.kind, tool.kind), document.edits.map { (it as AnnotationEdit.Add).annotation.kind })
        }
    }

    @Test
    fun theDrawingToolStaysArmedForTheNextStroke() = runTest {
        val (viewModel, document) = opened()
        viewModel.setAnnotationTool(AnnotationTool.Ink)
        viewModel.placeAnnotation(0, from, to, listOf(from, to))
        viewModel.placeAnnotation(0, to, from, listOf(to, from))
        advanceUntilIdle()

        assertEquals(AnnotationTool.Ink, viewModel.state.value.activeAnnotationTool)
        assertEquals(2, document.edits.size)
    }

    @Test
    fun aTapWithAMarkingToolMarksNothingAndKeepsItArmed() = runTest {
        for (tool in listOf(AnnotationTool.Highlight, AnnotationTool.Underline, AnnotationTool.Strikeout, AnnotationTool.Shape)) {
            val (viewModel, document) = opened()
            viewModel.setAnnotationTool(tool)
            // What the page reports for a plain tap, and for a finger that barely moved.
            viewModel.handlePageGesture(0, from, from, emptyList(), 10.0)
            viewModel.placeAnnotation(0, from, AnnotationPoint(from.x + 2.0, from.y - 1.5))
            advanceUntilIdle()

            assertTrue(tool.name, document.edits.isEmpty())
            assertFalse(viewModel.state.value.isDirty)
            assertEquals(tool, viewModel.state.value.activeAnnotationTool)
        }
    }

    @Test
    fun aStampOrSignatureIsPutDownWithoutLeavingEditContent() = runTest {
        val (viewModel, _) = opened()
        viewModel.openContentEdit()
        advanceUntilIdle()
        viewModel.selectImageStamp(byteArrayOf(1))

        viewModel.disarmAnnotationTool()

        assertEquals(AnnotationTool.Pointer, viewModel.state.value.activeAnnotationTool)
        assertNotNull(viewModel.state.value.contentEdit)
    }

    @Test
    fun aPlacementIsSpentByItsTap() = runTest {
        for (tool in listOf(AnnotationTool.TextNote, AnnotationTool.FreeText)) {
            val (viewModel, _) = opened()
            viewModel.setAnnotationTool(tool)
            viewModel.placeAnnotation(0, from, to)
            advanceUntilIdle()

            assertEquals(tool.name, AnnotationTool.Pointer, viewModel.state.value.activeAnnotationTool)
        }
        val (viewModel, _) = opened()
        viewModel.selectImageStamp(byteArrayOf(1))
        viewModel.placeAnnotation(0, from, from)
        advanceUntilIdle()
        assertEquals(AnnotationTool.Pointer, viewModel.state.value.activeAnnotationTool)
    }

    @Test
    fun anArmedToolIsPutDownWithoutTouchingTheDocument() = runTest {
        val (viewModel, document) = opened()
        viewModel.setAnnotationTool(AnnotationTool.Ink)

        viewModel.setAnnotationTool(AnnotationTool.Pointer)
        advanceUntilIdle()

        assertEquals(AnnotationTool.Pointer, viewModel.state.value.activeAnnotationTool)
        assertNull(armedSource(viewModel.state.value))
        assertTrue(document.edits.isEmpty())
        assertFalse(viewModel.state.value.isDirty)
    }

    @Test
    fun aChosenImageArmsAStampAndADrawnSignatureArmsASignature() = runTest {
        val (viewModel, _) = opened()
        viewModel.openSignaturePad()
        advanceUntilIdle()
        viewModel.useDrawnSignature(viewModel.state.value.documentId, byteArrayOf(1, 2, 3))
        assertTrue(viewModel.state.value.armedStampIsSignature)

        viewModel.selectImageStamp(byteArrayOf(4))
        assertEquals(AnnotationTool.Stamp, viewModel.state.value.activeAnnotationTool)
        assertFalse(viewModel.state.value.armedStampIsSignature)

        viewModel.pasteImageStamp(byteArrayOf(5))
        assertFalse(viewModel.state.value.armedStampIsSignature)
    }

    @Test
    fun clearingTheSelectionLetsGoOfASelectedAnnotation() = runTest {
        val (viewModel, document) = opened()
        viewModel.setAnnotationTool(AnnotationTool.Shape)
        viewModel.placeAnnotation(0, from, to)
        viewModel.setAnnotationTool(AnnotationTool.Pointer)
        advanceUntilIdle()
        viewModel.selectAnnotation(0, AnnotationPoint(20.0, 30.0))
        assertNotNull(viewModel.state.value.selectedAnnotationId)
        assertTrue(hasSelection(viewModel.state.value))

        viewModel.clearSelection()
        advanceUntilIdle()

        assertNull(viewModel.state.value.selectedAnnotationId)
        assertFalse(hasSelection(viewModel.state.value))
        assertEquals("letting go is not an edit", 1, document.edits.size)
    }

    @Test
    fun clearingTheSelectionLetsGoOfSelectedContent() = runTest {
        val (viewModel, _) = opened()
        viewModel.openContentEdit()
        advanceUntilIdle()
        viewModel.marqueeContent(0, AnnotationRect(0.0, 0.0, 100.0, 200.0))
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.contentEdit?.selection)

        viewModel.clearSelection()

        assertNull(viewModel.state.value.contentEdit?.selection)
        assertNotNull("the mode itself stays open", viewModel.state.value.contentEdit)
    }

    @Test
    fun clearingWithNothingSelectedChangesNothing() = runTest {
        val (viewModel, _) = opened()
        val before = viewModel.state.value

        viewModel.clearSelection()

        assertEquals(before, viewModel.state.value)
    }

    private suspend fun TestScope.opened(): Pair<ViewerViewModel, MarkedDocument> {
        val document = MarkedDocument()
        val viewModel = dispatchers.viewModel(OrganizeQueueCore(document))
        viewModel.open("a.pdf", byteArrayOf(1))
        viewModel.state.first { it.documentId != 0L && !it.isLoading }
        advanceUntilIdle()
        return viewModel to document
    }
}

/** Records every annotation edit and reports each added annotation back, so one can be selected. */
private class MarkedDocument(private val base: PdfDocument = RetypableDocument()) : PdfDocument by base {
    val edits = mutableListOf<AnnotationEdit>()
    private val added = mutableListOf<Annotation>()

    override fun annotations() = PdfCoreResult.Success(AnnotationSnapshot(added.toList(), true, edits.isNotEmpty(), false))

    override fun applyAnnotationEdit(edit: AnnotationEdit): PdfCoreResult<Unit> {
        edits += edit
        if (edit is AnnotationEdit.Add) added += edit.annotation.copy(id = added.size + 1L)
        return PdfCoreResult.Success(Unit)
    }
}
