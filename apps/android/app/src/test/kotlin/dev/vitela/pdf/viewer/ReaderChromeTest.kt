package dev.vitela.pdf.viewer

import dev.vitela.pdf.R
import dev.vitela.pdf.resources.StringResources
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The title bar's buttons: Undo and Redo are there in every mode, the page grid included. */
class ReaderChromeTest {
    private val open = ViewerState(pageCount = 3, documentId = 1)
    private val phone = 411f

    @Test
    fun theReaderOffersUndoRedoSearchAndTheMenu() {
        assertEquals(listOf(TopBarAction.Undo, TopBarAction.Redo, TopBarAction.Search, TopBarAction.More), topBarActions(open, phone))
    }

    @Test
    fun unsavedChangesAddAOneTapSave() {
        assertEquals(
            listOf(TopBarAction.Undo, TopBarAction.Redo, TopBarAction.Search, TopBarAction.Save, TopBarAction.More),
            topBarActions(open.copy(isDirty = true), 600f),
        )
    }

    @Test
    fun onAPhoneSaveTakesTheSearchButtonsPlaceAndTheMenuCarriesSearch() {
        val dirty = open.copy(isDirty = true)

        assertEquals(listOf(TopBarAction.Undo, TopBarAction.Redo, TopBarAction.Save, TopBarAction.More), topBarActions(dirty, phone))
        assertTrue(searchInMenu(dirty, phone))
        assertTrue(TopBarAction.Search in topBarActions(dirty, 480f))
        assertFalse(searchInMenu(dirty, 480f))
        // Nothing to save, nothing to make room for.
        assertFalse(searchInMenu(open, phone))
        // The page grid has neither search nor the menu.
        assertFalse(searchInMenu(dirty.copy(organize = OrganizeState()), phone))
    }

    @Test
    fun theUnsavedMarkerIsShortEnoughForThePhoneTitle() {
        assertEquals("Unsaved changes", StringResources.english.text(R.string.reader_unsaved))
        assertEquals("Sin guardar", StringResources.spanish.text(R.string.reader_unsaved))
    }

    @Test
    fun aNarrowBarLeavesSaveToTheMenuRatherThanHideUndoRedoOrSearch() {
        val dirty = open.copy(isDirty = true)

        assertEquals(listOf(TopBarAction.Undo, TopBarAction.Redo, TopBarAction.Search, TopBarAction.More), topBarActions(dirty, 320f))
        assertFalse(searchInMenu(dirty, 320f))
        assertTrue(TopBarAction.Save in topBarActions(dirty, 360f))
        // Save stays reachable: the menu carries both of its forms.
        assertTrue(DocumentMenuItem.SaveCopy.enabled(dirty))
    }

    @Test
    fun thePageGridKeepsUndoAndRedoBesideDone() {
        val grid = open.copy(organize = OrganizeState(), isDirty = true)

        assertEquals(listOf(TopBarAction.Undo, TopBarAction.Redo, TopBarAction.Done), topBarActions(grid, phone))
        assertEquals(listOf(TopBarAction.Undo, TopBarAction.Redo, TopBarAction.Done), topBarActions(grid, 320f))
    }

    @Test
    fun undoAndRedoFollowTheEditLog() {
        assertFalse(TopBarAction.Undo.enabled(open))
        assertFalse(TopBarAction.Redo.enabled(open))
        assertTrue(TopBarAction.Undo.enabled(open.copy(canUndoAnnotations = true)))
        assertFalse(TopBarAction.Redo.enabled(open.copy(canUndoAnnotations = true)))
        assertTrue(TopBarAction.Redo.enabled(open.copy(canRedoAnnotations = true)))
        // The log is the document's, not the annotation permission's: a page move in the grid is undone here too.
        assertTrue(TopBarAction.Undo.enabled(open.copy(canUndoAnnotations = true, annotationEditingAllowed = false, organize = OrganizeState())))
    }

    @Test
    fun undoAndRedoWaitWhileThePageGridIsBusy() {
        val busy = open.copy(canUndoAnnotations = true, canRedoAnnotations = true, organize = OrganizeState(busy = true))

        assertFalse(TopBarAction.Undo.enabled(busy))
        assertFalse(TopBarAction.Redo.enabled(busy))
        assertTrue(TopBarAction.Undo.enabled(busy.copy(organize = OrganizeState())))
    }

    @Test
    fun everyIconButtonIsDescribedInBothLanguages() {
        val described = mapOf(TopBarAction.Undo to "Undo", TopBarAction.Redo to "Redo", TopBarAction.Save to "Save", TopBarAction.More to "More actions")
        described.forEach { (action, english) ->
            assertEquals(english, StringResources.english.text(action.description!!))
            assertTrue(StringResources.spanish.text(action.description!!).isNotBlank())
        }
        assertEquals("Deshacer", StringResources.spanish.text(TopBarAction.Undo.description!!))
        assertEquals("Rehacer", StringResources.spanish.text(TopBarAction.Redo.description!!))
    }

    @Test
    fun theTabsHaveAnIconEachAndReadIsNotTheTextTool() {
        assertEquals(ReaderMode.entries.size, ReaderMode.entries.map { it.icon }.distinct().size)
        assertNotEquals(R.drawable.ic_shell_text, ReaderMode.Read.icon)
    }
}
