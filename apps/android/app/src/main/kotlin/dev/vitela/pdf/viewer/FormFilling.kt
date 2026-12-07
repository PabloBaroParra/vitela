package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.FormFieldValue
import dev.vitela.pdf.core.PdfCoreResult
import dev.vitela.pdf.core.PdfDocument
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Form fields: the panel, and filling in the document's AcroForm fields —
 * from a row, or by tapping the field on the page. Each fill is one undoable
 * entry in the shared edit log, so Undo and Redo keep working from the reader
 * chrome.
 *
 * pdfium paints a field's value from the appearance the core regenerates, so
 * a fill rebuilds the preview and the page re-renders showing it — the
 * Windows shell's approach. Over the page the shell only outlines the fields a
 * tap can reach while the panel is open.
 *
 * [isOnScreen] says whether a page is in the reader's view, so focusing a row
 * scrolls to its field only when it is not.
 */
internal class FormFilling(
    private val session: ViewerSession,
    private val annotations: AnnotationEditing,
    private val layout: PageLayout,
    private val isOnScreen: (pageIndex: Int) -> Boolean = { true },
) {
    private val state = session.state

    /** Opens the panel below the reader. Not over the Organize grid, which hides the pages a fill would redraw. */
    fun open() {
        val openDocument = session.document ?: return
        if (state.value.pageCount == 0 || state.value.organize != null || state.value.formFields != null) return
        state.value = state.value.copy(formFields = FormFieldsState())
        session.scope.launch {
            session.documentLane.withLock {
                if (session.document === openDocument) reread(openDocument)
            }
        }
    }

    fun close() {
        if (state.value.formFields != null) state.value = state.value.copy(formFields = null)
    }

    /**
     * Fills field [fieldId] with [value], for the document [documentId] its row
     * was built for. A row can still commit after another document replaced
     * it — a text field losing focus as the panel goes away — and its field id
     * means nothing against the new file, so that commit is dropped.
     */
    fun fill(documentId: Long, fieldId: Long, value: FormFieldValue) {
        val openDocument = session.document ?: return
        val panel = state.value.formFields ?: return
        if (documentId != state.value.documentId || !panel.fillAllowed) return
        val field = panel.fields.firstOrNull { it.id == fieldId } ?: return
        if (field.value == value) return
        // Shown before the core confirms it, so the same value arriving again
        // (Done, then the focus loss) is recognised as already committed.
        state.value = state.value.copy(formFields = panel.copy(fields = panel.fields.withValue(fieldId, value)))
        session.scope.launch {
            session.documentLane.withLock {
                if (session.document !== openDocument) return@withLock
                when (val result = withContext(session.compute) { openDocument.setFormFieldValue(fieldId, value) }) {
                    is PdfCoreResult.Success -> {
                        layout.markRedrawn()
                        state.value = state.value.copy(isDirty = true, revision = state.value.revision + 1)
                        // The fill sits in the shared log: Undo must light up.
                        annotations.refresh(openDocument)
                        if (layout.redraw(openDocument)) state.value = state.value.copy(status = FORM_FILLED)
                    }
                    is PdfCoreResult.Failure -> {
                        // Put the rows back to what the core holds, then say why.
                        reread(openDocument)
                        state.value = state.value.copy(status = userMessage(result.error))
                    }
                }
            }
        }
    }

    /**
     * A tap at [point] on page [pageIndex] while the panel is open and has
     * nothing armed: on a field, a checkbox toggles and a radio button is
     * chosen ([fieldTap]); any other field asks the panel to bring its row into
     * view and focus it, which full screen would hide, so full screen ends.
     * Either way the field becomes the highlighted one. Returns whether the
     * tap was a field's, so the reader does not also select or toggle on it.
     */
    fun tapPage(pageIndex: Int, point: AnnotationPoint): Boolean {
        val panel = state.value.formFields ?: return false
        if (panel.armed != null || session.document == null) return false
        val field = formFieldAt(panel.fields, pageIndex, point) ?: return false
        when (val action = fieldTap(field, point, panel.fillAllowed)) {
            is FieldTap.Fill -> {
                state.value = state.value.copy(formFields = panel.copy(focusedFieldId = field.id))
                fill(state.value.documentId, field.id, action.value)
            }
            FieldTap.Focus -> state.value = state.value.copy(
                formFields = panel.copy(focusedFieldId = field.id, focusRequest = field.id),
                immersive = false,
            )
        }
        return true
    }

    /**
     * A row of document [documentId] took focus: its field is the highlighted
     * one, and the reader scrolls to it when its page is not in view.
     */
    fun focus(documentId: Long, fieldId: Long) {
        val panel = state.value.formFields ?: return
        if (documentId != state.value.documentId) return
        val field = panel.fields.firstOrNull { it.id == fieldId } ?: return
        if (panel.focusedFieldId == fieldId && isOnScreen(field.pageIndex)) return
        state.value = state.value.copy(
            formFields = panel.copy(focusedFieldId = fieldId),
            annotationReveal = if (isOnScreen(field.pageIndex)) state.value.annotationReveal else AnnotationReveal(field.pageIndex, field.rect),
        )
    }

    /** The panel scrolled to and focused the row a page tap asked for. */
    fun consumeFocusRequest() {
        val panel = state.value.formFields ?: return
        if (panel.focusRequest != null) state.value = state.value.copy(formFields = panel.copy(focusRequest = null))
    }

    /**
     * Re-reads the fields into an open panel: at open, after a refused fill,
     * after a field is placed or moved, and after an undo or redo, neither of
     * which says which field it moved. An armed tap, the highlighted field and a
     * pending focus survive while their field does. Called with the document
     * lane held.
     */
    suspend fun reread(document: PdfDocument) {
        if (state.value.formFields == null) return
        val (result, allowed, authoring) = withContext(session.compute) {
            Triple(document.formFields(), document.formFillAllowed(), document.formAuthoringAllowed())
        }
        // Closed, or replaced by another document's, while the core answered.
        val panel = state.value.formFields ?: return
        if (session.document !== document) return
        when (result) {
            is PdfCoreResult.Success -> {
                val armed = panel.armed?.takeIf { authoring && (it !is FormFieldTap.Move || result.value.any { field -> field.id == it.fieldId }) }
                fun kept(id: Long?) = id?.takeIf { result.value.any { field -> field.id == it } }
                state.value = state.value.copy(
                    formFields = FormFieldsState(result.value, allowed, authoring, armed, loaded = true, focusedFieldId = kept(panel.focusedFieldId), focusRequest = kept(panel.focusRequest)),
                )
            }
            // Not loaded: "no form fields" would be a claim the core never made.
            is PdfCoreResult.Failure -> state.value = state.value.copy(
                formFields = FormFieldsState(fillAllowed = allowed, authoringAllowed = authoring),
                status = userMessage(result.error),
            )
        }
    }
}
