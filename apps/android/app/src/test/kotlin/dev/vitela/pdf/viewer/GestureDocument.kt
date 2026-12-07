package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.Annotation
import dev.vitela.pdf.core.AnnotationEdit
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationSnapshot
import dev.vitela.pdf.core.PageCharacters
import dev.vitela.pdf.core.PdfCoreResult
import dev.vitela.pdf.core.PdfDocument

/**
 * A two-page document for page gestures: it holds [annotationList] and applies
 * moves and resizes to it with an undo log of whole snapshots, like the core's,
 * and page 0 carries a line of text (see [LineCharacters]) so a word can be
 * selected. Everything else — the grid included — is [OrganizableDocument]'s.
 */
internal class GestureDocument(
    val annotationList: MutableList<Annotation> = mutableListOf(),
    private val base: PdfDocument = OrganizableDocument(pageCount = 2),
) : PdfDocument by base {
    val edits = mutableListOf<AnnotationEdit>()
    private val undoable = ArrayDeque<List<Annotation>>()
    private val redoable = ArrayDeque<List<Annotation>>()

    override fun annotations() = PdfCoreResult.Success(AnnotationSnapshot(annotationList.toList(), true, undoable.isNotEmpty(), redoable.isNotEmpty()))

    override fun applyAnnotationEdit(edit: AnnotationEdit): PdfCoreResult<Unit> {
        undoable.addLast(annotationList.toList())
        redoable.clear()
        edits += edit
        when (edit) {
            is AnnotationEdit.Resize -> annotationList.replaceAll { if (it.id == edit.id) it.copy(rect = edit.rect) else it }
            is AnnotationEdit.Move -> annotationList.replaceAll { if (it.id == edit.id) it.translated(edit.dx, edit.dy) else it }
            else -> Unit
        }
        return PdfCoreResult.Success(Unit)
    }

    override fun pageCharacters(pageIndex: Int): PdfCoreResult<PageCharacters> = PdfCoreResult.Success(LineCharacters("Hello world"))

    override fun undoAnnotations(): PdfCoreResult<Boolean> = swap(undoable, redoable)
    override fun redoAnnotations(): PdfCoreResult<Boolean> = swap(redoable, undoable)

    private fun swap(from: ArrayDeque<List<Annotation>>, to: ArrayDeque<List<Annotation>>): PdfCoreResult<Boolean> {
        val restored = from.removeLastOrNull() ?: return PdfCoreResult.Success(false)
        to.addLast(annotationList.toList())
        annotationList.clear()
        annotationList.addAll(restored)
        return PdfCoreResult.Success(true)
    }
}

/** A point on [GestureDocument]'s line of text, inside its first word. */
internal val ON_THE_WORD = AnnotationPoint(15.0, 705.0)
