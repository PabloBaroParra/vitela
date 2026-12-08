package dev.vitela.pdf.viewer

import dev.vitela.pdf.R
import dev.vitela.pdf.core.Annotation
import dev.vitela.pdf.core.AnnotationKind
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.ContentImage
import dev.vitela.pdf.core.ContentPath
import dev.vitela.pdf.core.ContentFontKind
import dev.vitela.pdf.core.ContentSelection
import dev.vitela.pdf.core.ContentTextBlock
import dev.vitela.pdf.core.ContentTextRun
import dev.vitela.pdf.core.PathPaint
import dev.vitela.pdf.resources.StringResources
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ReaderContextTest {
    private val highlight = Annotation(7, 0, AnnotationKind.Highlight, AnnotationRect(10.0, 20.0, 30.0, 8.0), DEFAULT_ANNOTATION_COLOR)

    private fun chips(state: ViewerState): List<ContextChip> {
        val selected = state.annotations.lastOrNull { it.id == state.selectedAnnotationId }
        return contextChips(state, annotationControls(state.annotationEditingAllowed, selected))
    }

    private fun label(chip: ContextChip) = StringResources.english.text(chip.label!!)

    @Test
    fun nothingSelectedShowsNoChips() {
        assertTrue(chips(ViewerState(pageCount = 1, annotationEditingAllowed = true)).isEmpty())
    }

    @Test
    fun selectedTextLeavesItsActionsToTheSelectionToolbar() {
        // Copy, markup and share sit on the floating bar over the selection, not in the chip row.
        val state = ViewerState(pageCount = 1, textSelection = TextSelection(0, emptyList(), "hello", 0, 5))

        assertTrue(chips(state).isEmpty())
    }

    @Test
    fun anEditableSelectedHighlightOffersEveryEditInOrder() {
        val state = ViewerState(pageCount = 1, annotations = listOf(highlight), selectedAnnotationId = 7, annotationEditingAllowed = true)

        assertEquals(
            listOf(ContextChip.Grow, ContextChip.Resize, ContextChip.MoveTo, ContextChip.Red, ContextChip.Gold, ContextChip.Delete),
            chips(state),
        )
    }

    @Test
    fun aSelectedAnnotationIsNotDeletableWithoutThePermission() {
        val state = ViewerState(pageCount = 1, annotations = listOf(highlight), selectedAnnotationId = 7, annotationEditingAllowed = false)

        assertTrue(chips(state).isEmpty())
    }

    @Test
    fun anArmedMoveOrInsertIsCancelledFromTheBannerNotAChip() {
        val adding = ViewerState(pageCount = 1, contentEdit = ContentEditState(adding = ContentAddition.Text))

        assertTrue(chips(adding).isEmpty())
        assertEquals(ArmedSource.ContentInsert, armedSource(adding))
    }

    @Test
    fun onlyTheCountChipHasNoFixedLabel() {
        assertEquals(listOf(ContextChip.Selected), ContextChip.entries.filter { it.label == null })
    }

    @Test
    fun aSelectionOfSeveralItemsOffersItsCountCopyCutDeleteAndClear() {
        val selection = ContentSelection(0, images = listOf(ContentImage(30, 0, AnnotationRect(10.0, 20.0, 30.0, 30.0), "Im1")), paths = listOf(ContentPath(40, 0, AnnotationRect(10.0, 80.0, 60.0, 0.0), PathPaint.Stroke)))
        val state = ViewerState(pageCount = 1, contentEdit = ContentEditState(selection = selection))

        assertEquals(listOf(ContextChip.Selected, ContextChip.CopySelection, ContextChip.CutSelection, ContextChip.DeleteSelection, ContextChip.ClearSelection), chips(state))
        assertEquals("2 selected", StringResources.english.plural(R.plurals.reader_selection_count, "other", selectedCount(state)))
        assertEquals("Delete", label(ContextChip.DeleteSelection))
        assertEquals("Copy", label(ContextChip.CopySelection))
        assertEquals("Cut", label(ContextChip.CutSelection))
    }

    @Test
    fun aSelectionHoldingTextAlsoOffersBoldItalicAndUnderline() {
        val run = ContentTextRun(10, 0, AnnotationRect(10.0, 150.0, 40.0, 12.0), "F1", ContentFontKind.Standard14, "Hello")
        val selection = ContentSelection(0, blocks = listOf(ContentTextBlock(listOf(run), run.bounds, run.text)))
        val state = ViewerState(pageCount = 1, contentEdit = ContentEditState(selection = selection))

        assertEquals(
            listOf(
                ContextChip.Selected, ContextChip.Bold, ContextChip.Italic, ContextChip.Underline,
                ContextChip.CopySelection, ContextChip.CutSelection, ContextChip.DeleteSelection, ContextChip.ClearSelection,
            ),
            chips(state),
        )
        assertEquals(listOf("Bold", "Italic", "Underline"), listOf(ContextChip.Bold, ContextChip.Italic, ContextChip.Underline).map(::label))
    }

    @Test
    fun aPickedImageOrShapeOffersItsDialogAndAWayToLetGo() {
        val image = ContentTarget.Image(ContentImage(30, 0, AnnotationRect(10.0, 20.0, 30.0, 30.0), "Im1"))
        val state = ViewerState(pageCount = 1, contentEdit = ContentEditState(picked = image))

        assertEquals(listOf(ContextChip.EditContent, ContextChip.ClearSelection), chips(state))
        assertEquals("Edit…", label(ContextChip.EditContent))
        assertEquals("Editar…", StringResources.spanish.text(ContextChip.EditContent.label!!))
    }
}
