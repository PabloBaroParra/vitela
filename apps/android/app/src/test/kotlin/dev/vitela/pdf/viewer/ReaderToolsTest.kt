package dev.vitela.pdf.viewer

import dev.vitela.pdf.resources.StringResources
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Test

/** The tool trays: what each lists, and that no two tiles of a tray can be told apart only by their label. */
class ReaderToolsTest {
    private fun labels(tiles: List<TrayTile>) = tiles.map { StringResources.english.text(it.label) }

    @Test
    fun theReadTrayListsTheShortcuts() {
        assertEquals(listOf("Edit text", "Highlight", "Sign", "Organize pages", "Compress", "Comments"), labels(QuickTile.entries))
    }

    @Test
    fun theEditTrayListsContentThenAnnotationThenPageTools() {
        assertEquals(
            listOf(
                "Edit text", "Add text", "Add image", "Paste content",
                "Select", "Highlight", "Underline", "Strikeout", "Draw", "Shape", "Note", "Text box", "Stamp", "Paste",
                "Organize pages", "Watermark",
            ),
            labels(EditTile.entries),
        )
    }

    @Test
    fun theContentTilesShowOnlyWhileEditTextIsOn() {
        assertEquals(listOf(EditTile.AddText, EditTile.AddImage, EditTile.PasteContent), EditTile.entries.filter { it.contentOnly })
    }

    @Test
    fun undoAndRedoLeftTheEditTrayForTheTitleBar() {
        assertFalse(labels(EditTile.entries).any { it == "Undo" || it == "Redo" })
    }

    @Test
    fun theSignTrayListsFormsTheDrawnSignatureAndTheCertificate() {
        assertEquals(listOf("Fill forms", "Draw signature", "Sign with certificate"), labels(SignTile.entries))
    }

    @Test
    fun noTwoTilesOfATrayShareAnIcon() {
        listOf<List<TrayTile>>(QuickTile.entries, EditTile.entries, SignTile.entries).forEach { tray ->
            val shared = tray.groupBy { it.icon }.filterValues { it.size > 1 }.values
            assertEquals("tiles sharing an icon", emptyList<List<TrayTile>>(), shared.toList())
        }
    }

    @Test
    fun theTwoPastesAreDrawnAsWhatTheyPaste() {
        assertEquals(dev.vitela.pdf.R.drawable.ic_tool_paste_content, EditTile.PasteContent.icon)
        assertEquals(dev.vitela.pdf.R.drawable.ic_tool_paste_image, EditTile.Paste.icon)
        assertNotEquals(EditTile.PasteContent.icon, EditTile.Paste.icon)
    }

    @Test
    fun theAnnotationTilesArmTheirOwnTool() {
        assertEquals(
            listOf(
                AnnotationTool.Pointer, AnnotationTool.Highlight, AnnotationTool.Underline, AnnotationTool.Strikeout,
                AnnotationTool.Ink, AnnotationTool.Shape, AnnotationTool.TextNote, AnnotationTool.FreeText,
            ),
            EditTile.entries.mapNotNull { it.tool },
        )
    }
}
