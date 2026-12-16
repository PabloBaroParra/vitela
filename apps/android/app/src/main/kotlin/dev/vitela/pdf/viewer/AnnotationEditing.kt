package dev.vitela.pdf.viewer

import dev.vitela.pdf.R
import dev.vitela.pdf.core.Annotation
import dev.vitela.pdf.core.AnnotationColor
import dev.vitela.pdf.core.AnnotationEdit
import dev.vitela.pdf.core.AnnotationKind
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.PdfCoreResult
import dev.vitela.pdf.core.PdfDocument
import dev.vitela.pdf.text.UiText
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

internal val IMAGE_STAMP_PLACED: UiText = UiText.Resource(R.string.status_stamp_placed)
internal val HISTORY_UNDONE: UiText = UiText.Resource(R.string.status_history_undone)
internal val HISTORY_REDONE: UiText = UiText.Resource(R.string.status_history_redone)

/**
 * The annotation toolbar and its gestures, plus undo/redo of the shared edit
 * log. A text selection is an input here: the markup tools turn it into
 * annotations, and a tap elsewhere clears it.
 *
 * [afterHistory] runs after every undo or redo that moved the log, with the
 * document lane held, for the features that show something of the log other
 * than annotations — the Form fields panel re-reads its values there.
 */
internal class AnnotationEditing(
    private val session: ViewerSession,
    private val selection: TextSelecting,
    private val layout: PageLayout,
    private val afterHistory: suspend (PdfDocument) -> Unit = {},
) {
    private val state = session.state
    private var stampBytes: ByteArray? = null
    /** What the status line says once the armed stamp lands — the prompt that armed it is spent by then. */
    private var stampPlaced = IMAGE_STAMP_PLACED
    private var historySteps = 0

    /**
     * True from an Undo or Redo tap until it has landed. The page grid's cards
     * are positions, and a history step moves pages: an edit aimed through a
     * card before the step lands would hit another page.
     */
    val historyRunning: Boolean get() = historySteps > 0

    fun setTool(tool: AnnotationTool) {
        if (!state.value.annotationEditingAllowed) return
        val textSelection = state.value.textSelection
        if (textSelection != null && tool in setOf(AnnotationTool.Highlight, AnnotationTool.Underline, AnnotationTool.Strikeout)) {
            applyEdits(markupTextSelection(tool, textSelection).map(AnnotationEdit::Add))
            selection.closeDrag()
            state.value = state.value.copy(activeAnnotationTool = AnnotationTool.Pointer, textSelection = null)
        } else {
            state.value = state.value.copy(activeAnnotationTool = tool)
        }
    }

    fun select(pageIndex: Int, point: AnnotationPoint) {
        val selected = annotationAt(state.value.annotations, pageIndex, point)
        state.value = state.value.copy(selectedAnnotationId = selected?.id)
    }

    /** Puts the armed tool down and nothing else: Edit content and the form panel stay as they are. */
    fun disarm() {
        if (state.value.activeAnnotationTool != AnnotationTool.Pointer) state.value = state.value.copy(activeAnnotationTool = AnnotationTool.Pointer)
    }

    /** Lets go of the selected annotation. Not an edit. */
    fun deselect() {
        if (state.value.selectedAnnotationId != null) state.value = state.value.copy(selectedAnnotationId = null)
    }

    /**
     * Previous/Next annotation: selects the neighbour in snapshot order and asks
     * the reader to reveal it. Only a selection and a scroll, never an edit, so
     * it works on a document that forbids annotating.
     */
    fun step(forward: Boolean) {
        val current = state.value
        if (!annotationNavigationEnabled(current)) return
        val target = annotationStep(current.annotations, current.selectedAnnotationId, forward) ?: return
        val position = current.annotations.indexOf(target) + 1
        state.value = current.copy(
            selectedAnnotationId = target.id,
            annotationReveal = annotationReveal(target),
            status = UiText.Resource(R.string.status_annotation_position, position, current.annotations.size),
        )
    }

    /** Consumed by the reader once it has scrolled, so the reveal fires once. */
    fun consumeReveal() {
        if (state.value.annotationReveal != null) state.value = state.value.copy(annotationReveal = null)
    }

    /**
     * A tap or a drag on page [pageIndex]. Returns whether the gesture did
     * something here — placed a mark, moved or resized the selection, selected
     * an annotation or let go of a text selection — so a tap that did none of
     * that is left for the reader's chrome toggle.
     */
    fun handlePageGesture(pageIndex: Int, origin: AnnotationPoint, current: AnnotationPoint, points: List<AnnotationPoint>, handleReach: Double): Boolean {
        if (state.value.activeAnnotationTool != AnnotationTool.Pointer) {
            place(pageIndex, origin, current, points)
            return true
        }
        val selected = selectedAnnotation()?.takeIf { it.pageIndex == pageIndex }
        return when (val mode = selected?.let { dragModeAt(it, origin, handleReach) }) {
            DragMode.Move -> {
                moveSelected(origin, current)
                true
            }
            is DragMode.Resize -> {
                resizeSelected(mode.corner, current)
                true
            }
            null -> {
                val hit = annotationAt(state.value.annotations, pageIndex, origin, hitSlop(handleReach))
                val hadTextSelection = state.value.textSelection != null
                // Only a tap gets here: an unclaimed pointer drag is the list's
                // scroll, and a drag-select starts from a long-press instead.
                selection.clear()
                if (hit != null) state.value = state.value.copy(selectedAnnotationId = hit.id)
                hit != null || hadTextSelection
            }
        }
    }

    fun place(pageIndex: Int, origin: AnnotationPoint, current: AnnotationPoint, points: List<AnnotationPoint> = emptyList()) {
        val tool = state.value.activeAnnotationTool
        if (!state.value.annotationEditingAllowed || tool == AnnotationTool.Pointer || (tool == AnnotationTool.Ink && points.size < 2)) return
        // A tool that stays armed sees every touch on the page; only a real drag is a mark. Ink has its own rule above.
        if (staysArmed(tool) && tool != AnnotationTool.Ink && !isPlacementDrag(origin, current)) return
        if (tool == AnnotationTool.Stamp) {
            val image = stampBytes ?: run {
                state.value = state.value.copy(status = UiText.Resource(R.string.status_stamp_missing_image))
                return
            }
            insertImageStamp(pageIndex, image, origin, stampPlaced)
        } else if (tool == AnnotationTool.FreeText) {
            // Like a Note, nothing reaches the core until the text is entered; the tap only
            // chooses where the box goes, wholly on the page.
            val page = state.value.pageSizes.getOrNull(pageIndex)
            val rect = if (page != null) freeTextPlacementRect(origin, page) else AnnotationRect(origin.x, origin.y - FREE_TEXT_HEIGHT_PT, FREE_TEXT_WIDTH_PT, FREE_TEXT_HEIGHT_PT)
            state.value = state.value.copy(freeText = FreeTextDraft(pageIndex, FreeTextTarget.Place(rect)))
        } else if (tool == AnnotationTool.TextNote) {
            // Nothing reaches the core yet: the prompt asks for the text first.
            val rect = requireNotNull(placementAnnotation(tool, pageIndex, origin, current).rect)
            state.value = state.value.copy(notePlacement = NotePlacement(pageIndex, rect))
        } else {
            applyEdit(AnnotationEdit.Add(placementAnnotation(tool, pageIndex, origin, current, points)))
        }
        if (!staysArmed(tool)) state.value = state.value.copy(activeAnnotationTool = AnnotationTool.Pointer)
    }

    /**
     * The Note prompt's **Add**: records the note with [text] exactly as typed,
     * as one undoable edit. [documentId] is the document the prompt was built
     * for — a prompt left over from a replaced document adds nothing — and a
     * blank text keeps the prompt open, since a note must say something.
     */
    fun addNote(documentId: Long, text: String) {
        val current = state.value
        val placement = current.notePlacement ?: return
        if (current.documentId != documentId || text.isBlank()) return
        state.value = current.copy(notePlacement = null)
        applyEdit(AnnotationEdit.Add(Annotation(0, placement.pageIndex, AnnotationKind.TextNote, placement.rect, null, contents = text)))
    }

    /**
     * **Read note**: shows the selected note's text exactly as the core holds
     * it. Not an edit — no document lane, no history, no dirty flag — so it
     * works when annotating is forbidden.
     */
    fun readNote() {
        val note = readableNote(state.value) ?: return
        state.value = state.value.copy(noteReading = NoteReading(note.pageIndex, note.contents.orEmpty()))
    }

    fun closeNoteReading() {
        if (state.value.noteReading != null) state.value = state.value.copy(noteReading = null)
    }

    /**
     * Reads [comment] and reveals where it sits. It selects its annotation
     * only when the canvas lists one: a comment the opened file carried has
     * an id (the core lifted it so it can be edited) but nothing on the
     * canvas — pdfium draws it — and an invisible selection would spend a
     * Back press and keep full-screen reading off.
     */
    fun readComment(comment: dev.vitela.pdf.core.PdfComment) {
        val current = state.value
        if (current.isLoading || current.organize != null || current.contentEdit != null || comment !in current.comments) return
        state.value = current.copy(
            selectedAnnotationId = comment.annotationId?.takeIf { id -> current.annotations.any { it.id == id } },
            annotationReveal = AnnotationReveal(comment.pageIndex, comment.rect),
            noteReading = NoteReading(comment.pageIndex, comment.contents, comment.author, comment.date),
        )
    }

    /** The Note prompt's **Cancel**: no annotation, no undo step. */
    fun cancelNote() {
        if (state.value.notePlacement == null) return
        state.value = state.value.copy(notePlacement = null, status = NOTE_PLACEMENT_CANCELED)
    }

    /**
     * **Edit text**: opens the text dialog on the selected text box, prefilled
     * with its text. Never on another kind, over the grid, or where the
     * document forbids annotating.
     */
    fun openFreeTextEditor() {
        val current = state.value
        if (!current.annotationEditingAllowed || current.organize != null || current.freeText != null) return
        val selected = selectedAnnotation()?.takeIf { it.kind == AnnotationKind.FreeText } ?: return
        state.value = current.copy(freeText = FreeTextDraft(selected.pageIndex, FreeTextTarget.Retype(selected.id, selected.contents.orEmpty())))
    }

    /** The text dialog's **Cancel**: no annotation, no undo step. Ignored while the core is answering — that edit is already on its way. */
    fun cancelFreeText() {
        val draft = state.value.freeText ?: return
        if (draft.busy) return
        state.value = state.value.copy(freeText = null, status = if (draft.target is FreeTextTarget.Place) FREE_TEXT_CANCELED else state.value.status)
    }

    /**
     * The text dialog's **Add** / **Save**, for the document [documentId] it
     * was built for. Blank text keeps the dialog open; a dialog left over from
     * a replaced document does nothing. The edit is sent as typed — and if the
     * core refuses it (a character Helvetica cannot show), the dialog stays
     * open with the refusal and the text, so the reader can fix it.
     */
    fun confirmFreeText(documentId: Long, text: String) {
        val current = state.value
        val draft = current.freeText ?: return
        if (current.documentId != documentId || draft.busy || text.isBlank()) return
        when (val target = draft.target) {
            is FreeTextTarget.Place -> commitFreeText(draft, AnnotationEdit.Add(Annotation(0, draft.pageIndex, AnnotationKind.FreeText, target.rect, null, contents = text)), FREE_TEXT_ADDED)
            is FreeTextTarget.Retype -> {
                val selected = current.annotations.lastOrNull { it.id == target.annotationId }
                when {
                    !current.annotationEditingAllowed || selected == null || selected.kind != AnnotationKind.FreeText ->
                        state.value = current.copy(freeText = null, status = ANNOTATION_CHANGED_UNDER_EDITOR)
                    // The core would accept it and record nothing; not asking keeps the message honest.
                    text == selected.contents -> state.value = current.copy(freeText = null, status = FREE_TEXT_UNCHANGED)
                    else -> commitFreeText(draft, AnnotationEdit.SetContents(target.annotationId, text), FREE_TEXT_EDITED)
                }
            }
        }
    }

    private fun commitFreeText(draft: FreeTextDraft, edit: AnnotationEdit, done: UiText) {
        val openDocument = session.document ?: return
        state.value = state.value.copy(freeText = draft.copy(busy = true, error = null))
        session.scope.launch {
            session.documentLane.withLock {
                if (session.document !== openDocument) return@withLock
                when (val result = withContext(session.compute) { openDocument.applyAnnotationEdit(edit) }) {
                    is PdfCoreResult.Success -> {
                        state.value = state.value.copy(freeText = null, isDirty = true, revision = state.value.revision + 1, status = done)
                        refresh(openDocument)
                    }
                    is PdfCoreResult.Failure -> state.value = state.value.copy(freeText = draft.copy(busy = false, error = userMessage(result.error)))
                }
            }
        }
    }

    /** [signature] marks the image as a drawn signature, so the reader is told it is placing one. */
    fun selectImageStamp(bytes: ByteArray, prompt: UiText = UiText.Resource(R.string.status_stamp_prompt), placed: UiText = IMAGE_STAMP_PLACED, signature: Boolean = false) {
        if (!state.value.annotationEditingAllowed) return
        stampBytes = bytes
        stampPlaced = placed
        state.value = state.value.copy(activeAnnotationTool = AnnotationTool.Stamp, armedStampIsSignature = signature, status = prompt)
    }

    /**
     * An image dropped on a page (T-092) lands where it was let go: [point] is
     * its top-left corner, sized by the core as any stamp. No tool is armed or
     * disarmed — the drop is a whole gesture of its own, not a second tap.
     */
    fun dropImageStamp(pageIndex: Int, point: AnnotationPoint, bytes: ByteArray) {
        if (!state.value.annotationEditingAllowed) {
            state.value = state.value.copy(status = DROP_NOT_ANNOTATABLE)
            return
        }
        insertImageStamp(pageIndex, bytes, point, IMAGE_DROPPED_PLACED)
    }

    fun moveSelected(origin: AnnotationPoint, current: AnnotationPoint) {
        val selected = selectedAnnotation() ?: return
        if (origin == current) return
        applyEdit(AnnotationEdit.Move(selected.id, current.x - origin.x, current.y - origin.y))
    }

    fun resizeSelected(corner: HandleCorner, point: AnnotationPoint) {
        val selected = selectedAnnotation() ?: return
        val rect = selected.rect ?: return
        applyEdit(AnnotationEdit.Resize(selected.id, annotationResizedRect(selected, corner, point) ?: return))
    }

    fun growSelected() {
        val selected = selectedAnnotation() ?: return
        selected.rect?.let { applyEdit(AnnotationEdit.Resize(selected.id, grownRect(it))) }
    }

    /**
     * **Resize**: opens the dimensions dialog on the selected annotation. Only
     * one with a rectangle — ink has none — and never over the grid.
     */
    fun openResizer() {
        val current = state.value
        if (!current.annotationEditingAllowed || current.organize != null) return
        val selected = selectedAnnotation() ?: return
        val rect = selected.rect ?: return
        state.value = current.copy(annotationResizer = AnnotationResizer(selected.id, selected.pageIndex, rect))
    }

    /** The dialog's **Cancel**: no edit, so redo survives. */
    fun cancelResizer() {
        if (state.value.annotationResizer != null) state.value = state.value.copy(annotationResizer = null)
    }

    /**
     * The dialog's **Resize**: [width] by [height] points as typed, keeping the
     * origin, for the document [documentId] the dialog was built for. A size
     * that is not finite and positive keeps the dialog open with what was
     * typed; an unchanged one records nothing, so redo survives. The dialog is
     * spent before the core answers, so a second tap finds nothing open, and
     * an annotation no longer as the dialog found it is left alone.
     */
    fun resize(documentId: Long, width: String, height: String) {
        val current = state.value
        val resizer = current.annotationResizer ?: return
        if (current.documentId != documentId) return
        val to = sizedAnnotationRect(resizer.rect, typedPoints(width), typedPoints(height))
        if (to == null) {
            state.value = current.copy(annotationResizer = resizer.copy(width = width, height = height, error = ANNOTATION_SIZE_INVALID))
            return
        }
        val selected = selectedAnnotation()
        val status = when {
            !current.annotationEditingAllowed || selected?.id != resizer.id || selected.rect != resizer.rect -> ANNOTATION_CHANGED
            to == resizer.rect -> ANNOTATION_SIZE_UNCHANGED
            else -> null
        }
        state.value = current.copy(annotationResizer = null, status = status ?: current.status)
        if (status == null) applyEdits(listOf(AnnotationEdit.Resize(resizer.id, to)), done = ANNOTATION_RESIZED)
    }

    /**
     * **Move to**: opens the position dialog on the selected annotation, at
     * the bottom-left of its bounds — ink included, through its points. Never
     * over the grid.
     */
    fun openPositioner() {
        val current = state.value
        if (!current.annotationEditingAllowed || current.organize != null) return
        val selected = selectedAnnotation() ?: return
        val bounds = selected.bounds ?: return
        state.value = current.copy(annotationPositioner = AnnotationPositioner(selected, bounds))
    }

    /** The dialog's **Cancel**: no edit, so redo survives. */
    fun cancelPositioner() {
        if (state.value.annotationPositioner != null) state.value = state.value.copy(annotationPositioner = null)
    }

    /**
     * The dialog's **Move**: puts the bottom-left at [x], [y] points as typed,
     * size kept, for the document [documentId] the dialog was built for. A
     * coordinate that is not finite keeps the dialog open with what was typed;
     * an unchanged position records nothing, so redo survives. The dialog is
     * spent before the core answers, and an annotation no longer as the dialog
     * found it is left alone.
     */
    fun position(documentId: Long, x: String, y: String) {
        val current = state.value
        val positioner = current.annotationPositioner ?: return
        if (current.documentId != documentId) return
        val offset = positionOffset(positioner.bounds, typedPoints(x), typedPoints(y))
        if (offset == null) {
            state.value = current.copy(annotationPositioner = positioner.copy(x = x, y = y, error = ANNOTATION_POSITION_INVALID))
            return
        }
        val status = when {
            !current.annotationEditingAllowed || selectedAnnotation() != positioner.annotation -> ANNOTATION_POSITION_CHANGED
            offset.x == 0.0 && offset.y == 0.0 -> ANNOTATION_POSITION_UNCHANGED
            else -> null
        }
        state.value = current.copy(annotationPositioner = null, status = status ?: current.status)
        if (status == null) applyEdits(listOf(AnnotationEdit.Move(positioner.annotation.id, offset.x, offset.y)), done = ANNOTATION_MOVED)
    }

    fun restyleSelected(color: AnnotationColor) {
        selectedAnnotation()?.takeIf { it.supportsRestyle }?.let { applyEdit(AnnotationEdit.Restyle(it.id, color)) }
    }

    fun deleteSelected() {
        selectedAnnotation()?.let { annotation ->
            applyEdit(AnnotationEdit.Remove(annotation.id))
            state.value = state.value.copy(selectedAnnotationId = null)
        }
    }

    fun undo() = applyHistory(undo = true)
    fun redo() = applyHistory(undo = false)

    /**
     * Re-reads the annotations and the edit log's undo/redo availability.
     * Every change to the shared log calls this, annotation or not: Undo must
     * light up after any queued edit.
     */
    suspend fun refresh(openDocument: PdfDocument) {
        when (val result = withContext(session.compute) { openDocument.annotations() }) {
            is PdfCoreResult.Success -> state.value = state.value.copy(
                annotations = result.value.annotations,
                comments = result.value.comments,
                annotationEditingAllowed = result.value.editingAllowed,
                canUndoAnnotations = result.value.canUndo,
                canRedoAnnotations = result.value.canRedo,
                selectedAnnotationId = state.value.selectedAnnotationId?.takeIf { id -> result.value.annotations.any { it.id == id } },
            )
            is PdfCoreResult.Failure -> state.value = state.value.copy(status = userMessage(result.error))
        }
    }

    private fun selectedAnnotation() = state.value.selectedAnnotationId?.let { id -> state.value.annotations.lastOrNull { it.id == id } }

    private fun applyEdit(edit: AnnotationEdit) = applyEdits(listOf(edit))

    /** [done], when given, is the status line once every edit landed; a refusal reports itself instead. */
    private fun applyEdits(edits: List<AnnotationEdit>, done: UiText? = null) {
        val openDocument = session.document ?: return
        if (!state.value.annotationEditingAllowed || edits.isEmpty()) return
        session.scope.launch {
            session.documentLane.withLock {
                if (session.document !== openDocument) return@withLock
                var applied = false
                for (edit in edits) {
                    when (val result = withContext(session.compute) { openDocument.applyAnnotationEdit(edit) }) {
                        is PdfCoreResult.Success -> applied = true
                        is PdfCoreResult.Failure -> {
                            if (applied) {
                                state.value = state.value.copy(isDirty = true, revision = state.value.revision + 1)
                                refresh(openDocument)
                            }
                            state.value = state.value.copy(status = userMessage(result.error))
                            return@withLock
                        }
                    }
                }
                state.value = state.value.copy(isDirty = true, revision = state.value.revision + 1, status = done ?: state.value.status)
                refresh(openDocument)
            }
        }
    }

    /**
     * History and the page grid take turns: a step is refused while a grid
     * edit or an import is with the core, and it marks the grid busy until it
     * lands, which is what refuses and greys the cards. Steps may queue behind
     * one another — the document lane keeps them in order.
     */
    private fun applyHistory(undo: Boolean) {
        val openDocument = session.document ?: return
        if (!historyRunning && state.value.organize?.busy == true) return
        historySteps++
        setGridBusy(true)
        session.scope.launch {
            try {
                session.documentLane.withLock {
                    if (session.document !== openDocument) return@withLock
                    val result = withContext(session.compute) { if (undo) openDocument.undoAnnotations() else openDocument.redoAnnotations() }
                    when (result) {
                        is PdfCoreResult.Success -> if (result.value) {
                            state.value = state.value.copy(isDirty = true, revision = state.value.revision + 1)
                            // An undo may have restored a page a move or delete took away,
                            // or a value a fill replaced: either way the preview is stale.
                            val shown = when {
                                layout.edited -> layout.reread(openDocument)
                                layout.redrawn -> layout.redraw(openDocument)
                                else -> true
                            }
                            refresh(openDocument)
                            afterHistory(openDocument)
                            // Said last, since the edit taken back may be one this tab does not show —
                            // unless the pages could not be redrawn: that reason is already in the status.
                            if (shown) state.value = state.value.copy(status = if (undo) HISTORY_UNDONE else HISTORY_REDONE)
                        }
                        is PdfCoreResult.Failure -> state.value = state.value.copy(status = userMessage(result.error))
                    }
                }
            } finally {
                historySteps--
                // Grid edits and imports are refused, not queued, while history runs — on historyRunning, not
                // only on busy, which an edit started before the grid was closed and reopened clears in its own
                // finally while a step still waits. So nothing else can hold the grid busy now.
                if (!historyRunning) setGridBusy(false)
            }
        }
    }

    private fun setGridBusy(busy: Boolean) {
        val organize = state.value.organize ?: return
        if (organize.busy != busy) state.value = state.value.copy(organize = organize.copy(busy = busy))
    }

    private fun insertImageStamp(pageIndex: Int, imageBytes: ByteArray, anchor: AnnotationPoint, placed: UiText) {
        val openDocument = session.document ?: return
        session.scope.launch {
            session.documentLane.withLock {
                if (session.document !== openDocument) return@withLock
                when (val placement = withContext(session.compute) { openDocument.stampPlacement(imageBytes, anchor) }) {
                    is PdfCoreResult.Success -> when (val result = withContext(session.compute) { openDocument.insertImageStamp(pageIndex, imageBytes, placement.value) }) {
                        is PdfCoreResult.Success -> {
                            val before = state.value.annotations
                            state.value = state.value.copy(isDirty = true, revision = state.value.revision + 1, status = placed)
                            refresh(openDocument)
                            // The core names the stamp; the picture is only the shell's to keep.
                            insertedStampId(before, state.value.annotations)?.let { id ->
                                state.value = state.value.copy(stampImages = state.value.stampImages + (id to imageBytes))
                            }
                        }
                        is PdfCoreResult.Failure -> state.value = state.value.copy(status = userMessage(result.error))
                    }
                    is PdfCoreResult.Failure -> state.value = state.value.copy(status = userMessage(placement.error))
                }
            }
        }
    }
}
