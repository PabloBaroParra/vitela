package dev.vitela.pdf.viewer

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Full-screen reading: which taps may hide or bring back the chrome, and when the mode is on offer at all. */
class ReaderImmersiveTest {
    private val reading = ViewerState(pageCount = 3, documentId = 1, annotationEditingAllowed = true)

    @Test
    fun aTapThatHitNothingOnThePlainReaderTogglesTheChrome() {
        assertTrue(chromeToggleOnTap(reading, consumed = false))
        assertTrue("the same tap brings it back", chromeToggleOnTap(reading.copy(immersive = true), consumed = false))
    }

    @Test
    fun aTapTheReaderUsedLeavesTheChromeAlone() {
        // An annotation it selected, or a text selection it let go of.
        assertFalse(chromeToggleOnTap(reading, consumed = true))
    }

    @Test
    fun anArmedToolOrModeKeepsEveryTapForItself() {
        listOf(
            reading.copy(activeAnnotationTool = AnnotationTool.Highlight),
            reading.copy(contentEdit = ContentEditState()),
            reading.copy(formFields = FormFieldsState(armed = FormFieldTap.Move(1, 0))),
            reading.copy(organize = OrganizeState()),
        ).forEach { assertFalse(chromeToggleOnTap(it, consumed = false)) }
    }

    @Test
    fun theFormFieldsPanelKeepsEveryTapFromTheToggle() {
        // Filling or authoring: a tap beside a field, or on a kind with no outline, must not hide the panel.
        assertFalse(chromeToggleOnTap(reading.copy(formFields = FormFieldsState()), consumed = false))
        assertFalse(chromeToggleOnTap(reading.copy(formFields = FormFieldsState(authoringAllowed = true)), consumed = false))
    }

    @Test
    fun onlyTheReadTabsTapTogglesTheChrome() {
        assertFalse(chromeToggleOnTap(reading, consumed = false, readTab = false))
    }

    @Test
    fun aSelectionOrAnOpenModeTakesFullScreenAway() {
        // Each would report through the status line full screen hides.
        listOf(
            reading.copy(selectedAnnotationId = 7),
            reading.copy(textSelection = TextSelection(0, emptyList(), "a", 0, 1)),
            reading.copy(contentEdit = ContentEditState()),
            reading.copy(formFields = FormFieldsState()),
        ).forEach {
            assertFalse(immersiveAvailable(it))
            assertFalse(chromeToggleOnTap(it, consumed = false))
        }
    }

    @Test
    fun fullScreenNeedsPagesAndNoGrid() {
        assertTrue(immersiveAvailable(reading))
        assertFalse(immersiveAvailable(ViewerState()))
        assertFalse(immersiveAvailable(reading.copy(organize = OrganizeState())))
    }

    @Test
    fun theListIsPaddedByAsMuchAsTheHiddenChromeLessTheStatusBarTheChipsKeep() {
        // The chrome above the chips ended 381 px down; in full screen the chips sit under a 63 px status bar inset.
        assertEquals(318, immersiveTopCompensation(immersive = true, chromeBottomPx = 381, statusInsetPx = 63))
        assertEquals("nothing while the chrome shows", 0, immersiveTopCompensation(immersive = false, chromeBottomPx = 381, statusInsetPx = 63))
        assertEquals("never negative", 0, immersiveTopCompensation(immersive = true, chromeBottomPx = 20, statusInsetPx = 63))
    }
}
