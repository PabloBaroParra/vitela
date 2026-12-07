package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.Annotation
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
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** Full-screen reading: a tap on nothing, or the button, hides the reader's chrome; leaving the document or opening the grid ends it. */
@OptIn(ExperimentalCoroutinesApi::class)
class ViewerViewModelImmersiveTest {
    @get:Rule
    val dispatchers = ViewerDispatcherRule()

    private val shape = Annotation(7, 0, AnnotationKind.Shape, AnnotationRect(40.0, 80.0, 100.0, 50.0), DEFAULT_ANNOTATION_COLOR)
    private val nothing = AnnotationPoint(300.0, 400.0)

    @Test
    fun aTapOnNothingHidesTheChromeAndASecondBringsItBack() = runTest {
        val viewModel = opened(GestureDocument())

        viewModel.handlePageGesture(0, nothing, nothing, emptyList(), 10.0)
        assertTrue(viewModel.state.value.immersive)

        viewModel.handlePageGesture(0, nothing, nothing, emptyList(), 10.0)
        assertFalse(viewModel.state.value.immersive)
    }

    @Test
    fun aTapThatSelectsAnAnnotationKeepsTheChrome() = runTest {
        val viewModel = opened(GestureDocument(mutableListOf(shape)))
        val onShape = AnnotationPoint(50.0, 90.0)

        viewModel.handlePageGesture(0, onShape, onShape, emptyList(), 10.0)

        assertEquals(7L, viewModel.state.value.selectedAnnotationId)
        assertFalse(viewModel.state.value.immersive)
    }

    @Test
    fun aTapThatLetsGoOfATextSelectionKeepsTheChrome() = runTest {
        val viewModel = opened(GestureDocument())
        viewModel.selectWordAt(0, ON_THE_WORD)
        viewModel.state.first { it.textSelection != null }

        viewModel.handlePageGesture(0, nothing, nothing, emptyList(), 10.0)

        assertEquals(null, viewModel.state.value.textSelection)
        assertFalse(viewModel.state.value.immersive)
    }

    @Test
    fun anArmedToolKeepsItsTap() = runTest {
        val viewModel = opened(GestureDocument())
        viewModel.setAnnotationTool(AnnotationTool.TextNote)

        viewModel.handlePageGesture(0, nothing, nothing, emptyList(), 10.0)

        assertNotNull("the tap placed the note instead", viewModel.state.value.notePlacement)
        assertFalse(viewModel.state.value.immersive)
    }

    @Test
    fun theButtonTogglesFullScreenButNotOverTheGrid() = runTest {
        val viewModel = opened(GestureDocument())

        viewModel.setImmersive(true)
        assertTrue(viewModel.state.value.immersive)
        viewModel.setImmersive(false)
        assertFalse(viewModel.state.value.immersive)

        viewModel.openOrganize()
        advanceUntilIdle()
        viewModel.setImmersive(true)
        assertFalse(viewModel.state.value.immersive)
    }

    @Test
    fun openingTheGridEndsFullScreen() = runTest {
        val viewModel = opened(GestureDocument())
        viewModel.setImmersive(true)

        viewModel.openOrganize()
        advanceUntilIdle()

        assertFalse(viewModel.state.value.immersive)
    }

    @Test
    fun leavingTheDocumentEndsFullScreen() = runTest {
        val viewModel = opened(GestureDocument())
        viewModel.setImmersive(true)

        viewModel.closeDocument()
        viewModel.state.first { it.documentId == 0L && !it.isLoading }

        assertFalse(viewModel.state.value.immersive)
    }

    @Test
    fun anotherDocumentOpensWithItsChrome() = runTest {
        val viewModel = dispatchers.viewModel(OrganizeQueueCore(GestureDocument(), GestureDocument()))
        viewModel.open("a.pdf", byteArrayOf(1))
        viewModel.state.first { it.documentId == 1L && !it.isLoading }
        viewModel.setImmersive(true)

        viewModel.open("b.pdf", byteArrayOf(2))
        viewModel.state.first { it.documentId == 2L && !it.isLoading }

        assertFalse(viewModel.state.value.immersive)
    }

    private suspend fun TestScope.opened(document: GestureDocument): ViewerViewModel {
        val viewModel = dispatchers.viewModel(OrganizeQueueCore(document))
        viewModel.open("a.pdf", byteArrayOf(1))
        viewModel.state.first { it.documentId != 0L && !it.isLoading }
        advanceUntilIdle()
        return viewModel
    }
}
