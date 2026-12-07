package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.FormField
import dev.vitela.pdf.core.FormFieldKind
import dev.vitela.pdf.core.FormFieldValue
import dev.vitela.pdf.core.NewFormField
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
 * With the Form fields panel open, a tap on a field fills it — a checkbox
 * toggles, a radio button is chosen — or brings its row into view and focuses
 * it, for what is typed or picked from a list.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class ViewerViewModelFormTapTest {
    @get:Rule
    val dispatchers = ViewerDispatcherRule()

    // FillableDocument: "Name" fills (10, 150)–(70, 170) and "Agree" (10, 120)–(22, 132) on page 0.
    private val onName = AnnotationPoint(30.0, 160.0)
    private val onAgree = AnnotationPoint(15.0, 125.0)
    private val onLarge = AnnotationPoint(45.0, 65.0)
    private val nothing = AnnotationPoint(80.0, 10.0)
    private val size = FormField(
        4, 0, "Size", FormFieldKind.RadioGroup(listOf("S", "L"), listOf(AnnotationRect(10.0, 60.0, 12.0, 12.0), AnnotationRect(40.0, 60.0, 12.0, 12.0))),
        FormFieldValue.Choice(null), AnnotationRect(10.0, 60.0, 42.0, 12.0),
    )

    @Test
    fun aTapOnACheckboxTicksIt() = runTest {
        val document = FillableDocument()
        val viewModel = withPanel(document)

        tap(viewModel, onAgree)

        assertEquals(listOf(2L to FormFieldValue.Checked(true)), document.fills)
        assertEquals(FORM_FILLED, viewModel.state.value.status)
        assertFalse("a tap the field used keeps the chrome", viewModel.state.value.immersive)
    }

    @Test
    fun aTapOnARadioButtonChoosesIt() = runTest {
        val document = FillableDocument(extraFields = listOf(size))
        val viewModel = withPanel(document)

        tap(viewModel, onLarge)

        assertEquals(listOf(4L to FormFieldValue.Choice("L")), document.fills)
    }

    @Test
    fun aTapOnATextFieldAsksThePanelToFocusItsRow() = runTest {
        val document = FillableDocument()
        val viewModel = withPanel(document)

        tap(viewModel, onName)

        val panel = viewModel.state.value.formFields!!
        assertEquals(1L, panel.focusedFieldId)
        assertEquals(1L, panel.focusRequest)
        assertTrue(document.fills.isEmpty())

        viewModel.consumeFormFieldFocusRequest()
        assertNull(viewModel.state.value.formFields!!.focusRequest)
        assertEquals("still the highlighted row", 1L, viewModel.state.value.formFields!!.focusedFieldId)
    }

    @Test
    fun aTapOnAFieldInFullScreenBringsThePanelBack() = runTest {
        val viewModel = withPanel(FillableDocument())
        viewModel.setImmersive(true)

        tap(viewModel, onName)

        assertFalse(viewModel.state.value.immersive)
    }

    @Test
    fun aFocusedRowIsKeptWhenThePanelRereads() = runTest {
        val viewModel = withPanel(FillableDocument())
        tap(viewModel, onName)

        tap(viewModel, onAgree)

        assertEquals("a tick moves the highlight to the checkbox", 2L, viewModel.state.value.formFields!!.focusedFieldId)
        viewModel.focusFormField(viewModel.state.value.documentId, 1)
        viewModel.fillFormField(viewModel.state.value.documentId, 1, FormFieldValue.Text("Grace"))
        advanceUntilIdle()
        assertEquals(1L, viewModel.state.value.formFields!!.focusedFieldId)
    }

    @Test
    fun aTapBesideEveryFieldFillsNothingAndKeepsThePanel() = runTest {
        val document = FillableDocument()
        val viewModel = withPanel(document)

        tap(viewModel, nothing)

        assertTrue(document.fills.isEmpty())
        assertNull(viewModel.state.value.formFields!!.focusedFieldId)
        assertFalse("the panel stays: no full screen while it is open", viewModel.state.value.immersive)
    }

    @Test
    fun withThePanelClosedAFieldIsNotFilledByATap() = runTest {
        val document = FillableDocument()
        val viewModel = opened(document)

        tap(viewModel, onAgree)

        assertTrue(document.fills.isEmpty())
    }

    @Test
    fun anArmedPlacementKeepsTheTapForItself() = runTest {
        val document = FillableDocument()
        val viewModel = withPanel(document)
        viewModel.armFormField(FormFieldTap.Place(NewFormField.Checkbox))

        // The screen sends an armed tap to the placement; one that reaches the reader fills nothing either.
        tap(viewModel, onAgree)

        assertTrue(document.fills.isEmpty())
        assertNull(viewModel.state.value.formFields!!.focusedFieldId)
    }

    @Test
    fun aDocumentThatForbidsFillingStillFocusesTheRow() = runTest {
        val document = FillableDocument(fillAllowed = false)
        val viewModel = withPanel(document)

        tap(viewModel, onAgree)

        assertTrue(document.fills.isEmpty())
        assertEquals(2L, viewModel.state.value.formFields!!.focusRequest)
    }

    @Test
    fun focusingARowWhosePageIsOffScreenScrollsToTheField() = runTest {
        val viewModel = withPanel(FillableDocument())
        viewModel.onReaderPositionChanged(ReaderPosition(first = 0, last = 0, current = 0, viewportWidthPx = 1000, zoomFactor = viewModel.state.value.zoomFactor))

        viewModel.focusFormField(viewModel.state.value.documentId, 3)

        assertEquals(AnnotationReveal(1, AnnotationRect(10.0, 150.0, 60.0, 20.0)), viewModel.state.value.annotationReveal)
        assertEquals(3L, viewModel.state.value.formFields!!.focusedFieldId)
    }

    @Test
    fun focusingARowWhosePageIsShownLeavesTheScrollAlone() = runTest {
        val viewModel = withPanel(FillableDocument())
        viewModel.onReaderPositionChanged(ReaderPosition(first = 0, last = 0, current = 0, viewportWidthPx = 1000, zoomFactor = viewModel.state.value.zoomFactor))

        viewModel.focusFormField(viewModel.state.value.documentId, 1)

        assertNull(viewModel.state.value.annotationReveal)
    }

    private fun TestScope.tap(viewModel: ViewerViewModel, at: AnnotationPoint) {
        viewModel.handlePageGesture(0, at, at, emptyList(), 10.0)
        advanceUntilIdle()
    }

    private suspend fun TestScope.withPanel(document: PdfDocument): ViewerViewModel {
        val viewModel = opened(document)
        viewModel.openFormFields()
        advanceUntilIdle()
        return viewModel
    }

    private suspend fun TestScope.opened(document: PdfDocument): ViewerViewModel {
        val viewModel = dispatchers.viewModel(OrganizeQueueCore(document))
        viewModel.open("a.pdf", byteArrayOf(1))
        viewModel.state.first { it.documentId != 0L && !it.isLoading }
        advanceUntilIdle()
        return viewModel
    }
}
