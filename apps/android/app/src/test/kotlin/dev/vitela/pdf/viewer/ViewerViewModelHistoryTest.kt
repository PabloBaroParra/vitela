package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.PdfCoreError
import dev.vitela.pdf.core.PdfDocument
import dev.vitela.pdf.text.UiText
import dev.vitela.pdf.text.english
import dev.vitela.pdf.text.spanish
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

/**
 * Undo and Redo from the title bar: they say what they did, since the edit
 * they take back may not be on screen, and they never overlap an edit of the
 * page grid, whose cards are positions that a history step moves.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class ViewerViewModelHistoryTest {
    @get:Rule
    val dispatchers = ViewerDispatcherRule()

    private fun ViewerViewModel.order() = state.value.pageSizes.map { it.widthPt.toInt() - 100 }

    @Test
    fun undoAndRedoSayWhatTheyDid() = runTest {
        val viewModel = openedWith(OrganizableDocument())
        viewModel.openOrganize()
        viewModel.organizeDelete(0)
        advanceUntilIdle()

        viewModel.undoAnnotations()
        advanceUntilIdle()
        assertEquals(HISTORY_UNDONE, viewModel.state.value.status)
        assertEquals("Last change undone.", viewModel.state.value.status.english())
        assertEquals("Último cambio deshecho.", viewModel.state.value.status.spanish())

        viewModel.redoAnnotations()
        advanceUntilIdle()
        assertEquals(HISTORY_REDONE, viewModel.state.value.status)
        assertEquals("Last change redone.", viewModel.state.value.status.english())
        assertEquals("Último cambio rehecho.", viewModel.state.value.status.spanish())
    }

    @Test
    fun anUndoWithNothingToTakeBackSaysNothing() = runTest {
        val viewModel = openedWith(OrganizableDocument())
        val before = viewModel.state.value.status

        viewModel.undoAnnotations()
        advanceUntilIdle()

        assertEquals(before, viewModel.state.value.status)
        assertFalse(viewModel.state.value.isDirty)
    }

    @Test
    fun aGridEditTappedWhileAnUndoIsOnItsWayIsRefused() = runTest {
        val document = OrganizableDocument(pageCount = 4)
        val viewModel = openedWith(document)
        viewModel.openOrganize()
        viewModel.organizeMove(0, 1)
        advanceUntilIdle()
        assertEquals(listOf(1, 0, 2, 3), viewModel.order())

        viewModel.undoAnnotations()
        // The card still shows the layout the undo is about to change: its index names another page by the time it lands.
        assertTrue("the grid goes idle-less while history runs", viewModel.state.value.organize!!.busy)
        viewModel.organizeDelete(0)
        viewModel.organizeRotate(1, 90)
        advanceUntilIdle()

        assertEquals(listOf(0, 1, 2, 3), viewModel.order())
        assertEquals(1, document.edits.size)
        assertFalse(viewModel.state.value.organize!!.busy)
    }

    @Test
    fun aGridEditTappedRightAfterOpeningTheGridOverARunningUndoIsRefused() = runTest {
        val document = OrganizableDocument(pageCount = 4)
        val viewModel = openedWith(document)
        viewModel.openOrganize()
        viewModel.organizeDelete(0)
        advanceUntilIdle()
        viewModel.closeOrganize()

        viewModel.undoAnnotations()
        viewModel.openOrganize()
        viewModel.organizeDelete(0)
        advanceUntilIdle()

        assertEquals(listOf(0, 1, 2, 3), viewModel.order())
        assertEquals(1, document.edits.size)
    }

    @Test
    fun anUndoTappedWhileAGridEditIsOnItsWayIsRefused() = runTest {
        val document = OrganizableDocument(pageCount = 4)
        val viewModel = openedWith(document)
        viewModel.openOrganize()
        viewModel.organizeMove(0, 1)
        advanceUntilIdle()

        viewModel.organizeDelete(3)
        viewModel.undoAnnotations()
        advanceUntilIdle()

        assertEquals("the delete landed and nothing was undone under it", listOf(1, 0, 2), viewModel.order())
        assertEquals(2, document.edits.size)
    }

    @Test
    fun twoQuickUndosBothLandInOrder() = runTest {
        val viewModel = openedWith(OrganizableDocument(pageCount = 4))
        viewModel.openOrganize()
        viewModel.organizeDelete(0)
        advanceUntilIdle()
        viewModel.organizeDelete(0)
        advanceUntilIdle()

        viewModel.undoAnnotations()
        viewModel.undoAnnotations()
        advanceUntilIdle()

        assertEquals(listOf(0, 1, 2, 3), viewModel.order())
        assertFalse(viewModel.state.value.organize!!.busy)
    }

    @Test
    fun anUndoWhosePagesCannotBeRedrawnKeepsTheReasonInsteadOfClaimingIt() = runTest {
        val failure = "The page could not be redrawn with your changes. They are still pending save."
        val viewModel = openedWith(OrganizableDocument(previewFailure = PdfCoreError.Failed(UiText.Verbatim(failure))))
        viewModel.openOrganize()
        viewModel.organizeDelete(0)
        advanceUntilIdle()
        viewModel.closeOrganize()

        viewModel.undoAnnotations()
        advanceUntilIdle()

        assertEquals(failure, viewModel.state.value.status.english())
        assertTrue("the step itself was taken", viewModel.state.value.canRedoAnnotations)
    }

    @Test
    fun aGridEditOrImportIsRefusedWhileAnUndoWaitsEvenOnceAnEarlierEditClearedBusy() = runTest {
        val document = HistoryHookDocument(OrganizableDocument(pageCount = 4))
        val core = OrganizeQueueCore(document)
        val viewModel = dispatchers.viewModel(core)
        viewModel.open("a.pdf", byteArrayOf(1))
        viewModel.state.first { it.documentId != 0L && !it.isLoading }
        advanceUntilIdle()
        viewModel.openOrganize()
        viewModel.organizeDelete(0)
        advanceUntilIdle()

        // A second edit is on its way when the grid closes; the undo tapped then queues behind it,
        // and the grid reopened over it is busy until that edit's own finally clears the flag.
        viewModel.organizeRotate(0, 90)
        viewModel.closeOrganize()
        viewModel.undoAnnotations()
        viewModel.openOrganize()
        var busyWhenTheUndoRan: Boolean? = null
        document.onUndo = {
            // Stepped to the undo itself: the rotate has landed and cleared busy, the undo has not.
            busyWhenTheUndoRan = viewModel.state.value.organize?.busy
            viewModel.organizeDelete(0)
            viewModel.importPdfs(listOf(ImportSource("b.pdf", byteArrayOf(0, 2))))
        }
        advanceUntilIdle()

        assertEquals("only busy would have let them through", false, busyWhenTheUndoRan)
        assertEquals("the delete and the rotate, nothing tapped during the undo", 2, document.base.edits.size)
        assertTrue(core.preparations.isEmpty())
        assertFalse(viewModel.state.value.organize!!.busy)
    }

    private suspend fun TestScope.openedWith(document: PdfDocument): ViewerViewModel {
        val viewModel = dispatchers.viewModel(OrganizeQueueCore(document))
        viewModel.open("a.pdf", byteArrayOf(1))
        viewModel.state.first { it.documentId != 0L && !it.isLoading }
        advanceUntilIdle()
        return viewModel
    }
}

/** Runs [onUndo] as the core takes the step, with the lane held: the moment between an earlier edit landing and the undo landing. */
private class HistoryHookDocument(val base: OrganizableDocument) : PdfDocument by base {
    var onUndo: () -> Unit = {}

    override fun undoAnnotations(): dev.vitela.pdf.core.PdfCoreResult<Boolean> {
        onUndo()
        onUndo = {}
        return base.undoAnnotations()
    }
}
