package dev.vitela.pdf.viewer

import dev.vitela.pdf.R
import dev.vitela.pdf.core.ContentSelection
import dev.vitela.pdf.resources.StringResources
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ReaderModesTest {
    @Test
    fun stayingInTheSameModeUndoesNothing() {
        val state = ViewerState(activeAnnotationTool = AnnotationTool.Ink, contentEdit = ContentEditState())

        assertEquals(ModeExit.None, modeExit(ReaderMode.Edit, ReaderMode.Edit, state))
    }

    @Test
    fun leavingEditDisarmsTheToolAndClosesContentEditing() {
        val state = ViewerState(activeAnnotationTool = AnnotationTool.Highlight, contentEdit = ContentEditState())

        val exit = modeExit(ReaderMode.Edit, ReaderMode.Read, state)

        assertTrue(exit.disarmTool)
        assertTrue(exit.closeContentEdit)
        assertFalse(exit.closeFormFields)
    }

    @Test
    fun leavingEditWithNothingArmedUndoesNothing() {
        assertEquals(ModeExit.None, modeExit(ReaderMode.Edit, ReaderMode.Sign, ViewerState()))
    }

    @Test
    fun leavingSignClosesTheFormFieldsPanel() {
        val state = ViewerState(formFields = FormFieldsState())

        assertEquals(ModeExit(disarmTool = false, closeContentEdit = false, closeFormFields = true), modeExit(ReaderMode.Sign, ReaderMode.Edit, state))
    }

    @Test
    fun leavingSignDisarmsADrawnSignatureWaitingForItsTap() {
        val state = ViewerState(activeAnnotationTool = AnnotationTool.Stamp)

        assertEquals(ModeExit(disarmTool = true, closeContentEdit = false, closeFormFields = false), modeExit(ReaderMode.Sign, ReaderMode.Read, state))
    }

    private val open = ViewerState(pageCount = 3, documentId = 1, annotationEditingAllowed = true)

    @Test
    fun backLeavesADocumentWithNothingToCancel() {
        assertEquals(BackAction.LeaveDocument, backAction(open, searchOpen = false))
    }

    @Test
    fun backPutsAnArmedToolDownBeforeAnythingElse() {
        val armed = open.copy(activeAnnotationTool = AnnotationTool.Ink, selectedAnnotationId = 7)

        assertEquals(BackAction.DisarmTool, backAction(armed, searchOpen = true))
        assertEquals(BackAction.DisarmTool, backAction(open.copy(contentEdit = ContentEditState(adding = ContentAddition.Text)), searchOpen = false))
        assertEquals(BackAction.DisarmTool, backAction(open.copy(formFields = FormFieldsState(armed = FormFieldTap.Move(1, 0))), searchOpen = false))
    }

    @Test
    fun backClearsASelectionBeforeItClosesAnything() {
        val text = open.copy(textSelection = TextSelection(0, emptyList(), "hello", 0, 5))
        val annotation = open.copy(selectedAnnotationId = 7)
        val content = open.copy(contentEdit = ContentEditState(selection = ContentSelection(0)))

        assertTrue(hasSelection(text) && hasSelection(annotation) && hasSelection(content))
        assertFalse(hasSelection(open))
        listOf(text, annotation, content).forEach { assertEquals(BackAction.ClearSelection, backAction(it, searchOpen = true)) }
    }

    @Test
    fun backThenClosesSearchContentEditingAndTheFormPanelInTurn() {
        val both = open.copy(contentEdit = ContentEditState(), formFields = FormFieldsState())

        assertEquals(BackAction.CloseSearch, backAction(both, searchOpen = true))
        assertEquals(BackAction.CloseContentEdit, backAction(both, searchOpen = false))
        assertEquals(BackAction.CloseFormFields, backAction(both.copy(contentEdit = null), searchOpen = false))
    }

    @Test
    fun backLeavesFullScreenOnceNothingIsArmedOrSelected() {
        val immersive = open.copy(immersive = true, contentEdit = ContentEditState(), formFields = FormFieldsState())

        assertEquals(BackAction.ExitImmersive, backAction(immersive, searchOpen = true))
        assertEquals(BackAction.DisarmTool, backAction(immersive.copy(activeAnnotationTool = AnnotationTool.Ink, contentEdit = null), searchOpen = false))
        assertEquals(BackAction.ClearSelection, backAction(immersive.copy(selectedAnnotationId = 7), searchOpen = false))
    }

    @Test
    fun aPickedImageIsASelectionBackLetsGoOf() {
        val picked = open.copy(contentEdit = ContentEditState(picked = ContentTarget.Image(dev.vitela.pdf.core.ContentImage(30, 0, dev.vitela.pdf.core.AnnotationRect(0.0, 0.0, 10.0, 10.0), null))))

        assertTrue(hasSelection(picked))
        assertEquals(BackAction.ClearSelection, backAction(picked, searchOpen = false))
    }

    @Test
    fun backOverThePageGridReturnsToTheReader() {
        // The grid hides the search row and every selection, so none of them may take a press first.
        val grid = open.copy(organize = OrganizeState(), selectedAnnotationId = 7)

        assertEquals(BackAction.CloseOrganize, backAction(grid, searchOpen = true))
    }

    @Test
    fun eachBackActionReachesItsOwnHandler() {
        val ran = mutableListOf<BackAction>()
        val actions = BackActions(
            onCloseOrganize = { ran += BackAction.CloseOrganize }, onDisarmTool = { ran += BackAction.DisarmTool },
            onClearSelection = { ran += BackAction.ClearSelection }, onCloseSearch = { ran += BackAction.CloseSearch },
            onCloseContentEdit = { ran += BackAction.CloseContentEdit }, onCloseFormFields = { ran += BackAction.CloseFormFields },
            onLeaveDocument = { ran += BackAction.LeaveDocument }, onExitImmersive = { ran += BackAction.ExitImmersive },
        )

        BackAction.entries.forEach(actions::run)

        assertEquals(BackAction.entries, ran)
    }

    @Test
    fun theBackActionsAreListedInTheOrderTheyAreTried() {
        assertEquals(
            listOf(
                BackAction.CloseOrganize, BackAction.DisarmTool, BackAction.ClearSelection, BackAction.ExitImmersive, BackAction.CloseSearch,
                BackAction.CloseContentEdit, BackAction.CloseFormFields, BackAction.LeaveDocument,
            ),
            BackAction.entries,
        )
    }

    @Test
    fun backDoesNothingWhileTheDocumentCannotBeLeft() {
        assertNull(backAction(open.copy(isLoading = true, activeAnnotationTool = AnnotationTool.Ink), searchOpen = true))
        assertNull(backAction(open.copy(signRunning = true), searchOpen = false))
    }

    @Test
    fun theTabsAreReadEditAndSign() {
        assertEquals(listOf("Read", "Edit", "Sign"), ReaderMode.entries.map { StringResources.english.text(it.label) })
        assertEquals(listOf("Leer", "Editar", "Firmar"), ReaderMode.entries.map { StringResources.spanish.text(it.label) })
    }

    @Test
    fun theModeBarHidesWhileThePageGridIsOpen() {
        assertTrue(modeBarVisible(ViewerState(pageCount = 3)))
        assertFalse(modeBarVisible(ViewerState(pageCount = 3, organize = OrganizeState())))
    }

    @Test
    fun theHomeScreenShowsUntilADocumentHasPages() {
        assertTrue(showsHome(ViewerState()))
        assertFalse(showsHome(ViewerState(pageCount = 1)))
    }

    private fun pageLabel(state: ViewerState) = StringResources.english.text(R.string.reader_page_of, pageNumber(state), state.pageCount)

    @Test
    fun thePagePillCountsFromOne() {
        assertEquals("1 of 4", pageLabel(ViewerState(pageCount = 4, pageIndex = 0)))
        assertEquals("4 of 4", pageLabel(ViewerState(pageCount = 4, pageIndex = 3)))
    }
}
