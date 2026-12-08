package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.PageContent
import dev.vitela.pdf.core.PdfCoreResult
import dev.vitela.pdf.core.PdfDocument
import dev.vitela.pdf.text.UiText
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Edit content: retyping a line of text the page itself paints — a block, the
 * runs the core groups on one line — keeping its position and, unless its first
 * run is a composite font, its font; moving one, keeping its text, font and
 * size; or deleting it;
 * resizing an image it paints, keeping its top-left corner; moving one,
 * keeping its size; replacing its picture, keeping its box; and deleting
 * one; and the same resize, move and delete for a vector path — a table
 * border, a rule, a shaded box. Each is one undoable entry in the shared edit log.
 *
 * Nothing is drawn in place of the words or the picture: only the renderer can
 * paint them, so an edit rebuilds the preview and the page re-renders showing
 * it — the Windows shell's approach. What this shell draws is the outline of
 * each block, image and path, from the content as the core last reported it.
 *
 * Unlike the Windows shell, which writes as the reader types, a retype here is
 * committed from a dialog: one tap, one edit. A second retype of the same block
 * sends the block as the core now reports it — same first run, new text — and the
 * core folds it into the queued edit instead of stacking another; so does moving
 * a block again, or an image.
 *
 * This class owns the mode — arming it, reading pages, routing a tap and
 * landing an accepted edit. The edits themselves live in [TextBlockEditing],
 * [ImageEditing], [PathEditing], [ContentInserting] and, for several items at
 * once, [SelectionEditing] and [ClipboardEditing].
 */
internal class ContentEditing(
    private val session: ViewerSession,
    private val annotations: AnnotationEditing,
    private val layout: PageLayout,
    private val selection: TextSelecting,
) {
    private val state = session.state

    /** Pages whose content is being read, so a page shown twice in a row is read once. */
    private val reading = mutableSetOf<Int>()

    /**
     * The core's content base generation every page this mode holds was read at;
     * null until the first read of this mode. A different answer means the core
     * wrote the pending edits into a new in-memory base, which renumbers every
     * item: see [catchUp]. Read and written with the document lane held.
     */
    private var baseGeneration: Long? = null

    /** [baseGeneration], so a caller can tell whether a [landed] edit had to catch the pages up. */
    val readGeneration: Long? get() = baseGeneration

    /** Retyping, moving and deleting text blocks. */
    val text = TextBlockEditing(session, this)

    /** Resizing, moving, replacing and deleting images. */
    val images = ImageEditing(session, this)

    /** Resizing, moving and deleting vector paths. */
    val paths = PathEditing(session, this)

    /** Adding new text and images. */
    val inserts = ContentInserting(session, this)

    /** Gathering several items on a page, then moving or deleting them at once. */
    val selections = SelectionEditing(session, this)

    /** Copying, cutting and pasting the selection. */
    val clipboard = ClipboardEditing(session, this)

    /** Bold, italic and underline on the open editor's block or the selection's text. */
    val styles = TextStyling(session, this)

    /**
     * Arms the mode. Not over the Organize grid, which hides the pages a
     * retype would redraw. One mode claims a page tap at a time, so an armed
     * annotation tool and a text selection are dropped.
     *
     * Armed before the permission is known, then backed out if the core
     * refuses: asked on the UI thread, the question would wait for the
     * document's lock behind whatever render holds it.
     */
    fun open() {
        val openDocument = session.document ?: return
        if (state.value.pageCount == 0 || state.value.organize != null || state.value.contentEdit != null) return
        selection.clear()
        baseGeneration = null
        state.value = state.value.copy(
            contentEdit = ContentEditState(hasClip = session.contentClip != null),
            activeAnnotationTool = AnnotationTool.Pointer,
            selectedAnnotationId = null,
            status = CONTENT_EDIT_ARMED,
        )
        session.scope.launch {
            session.documentLane.withLock {
                if (session.document !== openDocument || state.value.contentEdit == null) return@withLock
                if (!withContext(session.compute) { openDocument.contentEditingAllowed() }) {
                    state.value = state.value.copy(contentEdit = null, status = CONTENT_EDIT_FORBIDDEN)
                }
            }
        }
    }

    fun close() {
        baseGeneration = null
        if (state.value.contentEdit != null) state.value = state.value.copy(contentEdit = null, status = CONTENT_EDIT_OFF)
    }

    /** Disarms a move of a text block, an image or a path: the next tap opens what it hits. */
    fun cancelMove() {
        val mode = state.value.contentEdit ?: return
        if (mode.moving != null) state.value = state.value.copy(contentEdit = mode.copy(moving = null), status = MOVE_CANCELLED)
    }

    /** The reader laid out page [pageIndex]: read its content once, for the outlines. */
    fun pageShown(pageIndex: Int) {
        val openDocument = session.document ?: return
        val mode = state.value.contentEdit ?: return
        if (pageIndex in mode.blocks || !reading.add(pageIndex)) return
        session.scope.launch {
            try {
                session.documentLane.withLock {
                    if (session.document === openDocument && state.value.contentEdit?.blocks?.containsKey(pageIndex) == false) read(openDocument, pageIndex)
                }
            } finally {
                reading.remove(pageIndex)
            }
        }
    }

    /**
     * A tap at [point] on page [pageIndex]: places an armed insert or move,
     * else opens the text block it meant, or picks the image or path it meant —
     * outlined with handles to drag, its dialog one Edit… away — reading the page
     * first if it has not been. A tap on nothing lets go of what was picked.
     * [reach] is how far off an item, in points, a tap may land and still mean it.
     */
    fun tap(pageIndex: Int, point: AnnotationPoint, reach: Double) {
        val openDocument = session.document ?: return
        val armed = state.value.contentEdit ?: return
        armed.adding?.let { addition ->
            return if (addition == ContentAddition.Paste) clipboard.place(openDocument, pageIndex, point) else inserts.place(openDocument, addition, pageIndex, point)
        }
        when (val moving = armed.moving) {
            is ContentTarget.Block -> return text.move(openDocument, moving.block, pageIndex, point)
            is ContentTarget.Image -> return images.move(openDocument, moving.image, pageIndex, point)
            is ContentTarget.Path -> return paths.move(openDocument, moving.path, pageIndex, point)
            null -> Unit
        }
        // With a selection a tap adds to it, takes from it or ends it; it opens no dialog.
        armed.selection?.let { return selections.tap(openDocument, it, pageIndex, point, reach) }
        session.scope.launch {
            session.documentLane.withLock {
                if (session.document !== openDocument) return@withLock
                val content = contentOf(openDocument, pageIndex) ?: return@withLock
                val mode = state.value.contentEdit ?: return@withLock
                state.value = when (val hit = contentAt(content.blocks, content.images, point, reach, content.paths)) {
                    null -> state.value.copy(contentEdit = mode.copy(picked = null), status = if (mode.picked != null) SELECTION_CLEARED else CONTENT_EDIT_MISSED)
                    is ContentTarget.Block -> {
                        // Asked as the dialog opens, not once per mode: an annotation, an import or a signature since changes the answer.
                        val canCheckpoint = canCheckpoint(openDocument)
                        val style = styles.buttonsFor(openDocument, hit.block.runs)
                        state.value.copy(contentEdit = mode.copy(editor = TextBlockEditor(hit.block, canCheckpoint = canCheckpoint, style = style), resizer = null, shaper = null, picked = null))
                    }
                    is ContentTarget.Image, is ContentTarget.Path -> {
                        val large = !bodyDragAllowed(hit.bounds, state.value.pageSizes.getOrNull(pageIndex))
                        val status = if (large) LARGE_PICKED else if (hit is ContentTarget.Image) IMAGE_PICKED else PATH_PICKED
                        state.value.copy(contentEdit = mode.copy(picked = hit), status = status)
                    }
                }
            }
        }
    }

    /**
     * **Edit…** on the picked image or shape: opens the dialog a tap used to —
     * exact size, move, replace, delete — and lets go of the pick.
     */
    fun editPicked() {
        val mode = state.value.contentEdit ?: return
        state.value = state.value.copy(
            contentEdit = when (val picked = mode.picked) {
                is ContentTarget.Image -> mode.copy(picked = null, resizer = ImageResizer(picked.image), editor = null, shaper = null)
                is ContentTarget.Path -> mode.copy(picked = null, shaper = PathShaper(picked.path), editor = null, resizer = null)
                is ContentTarget.Block, null -> return
            },
        )
    }

    /** Lets go of the picked image or shape, touching nothing in the document. */
    fun unpick() {
        val mode = state.value.contentEdit ?: return
        if (mode.picked != null) state.value = state.value.copy(contentEdit = mode.copy(picked = null), status = SELECTION_CLEARED)
    }

    /**
     * A drag of the picked image or shape on page [pageIndex], from [from] to
     * [to] in PDF points: its body moves it by the finger's travel, a corner
     * resizes it with the opposite corner anchored and the finger kept on the
     * page. Either is one undo step, and the pick follows the item.
     */
    fun dragPicked(pageIndex: Int, mode: DragMode, from: AnnotationPoint, to: AnnotationPoint) {
        val openDocument = session.document ?: return
        val picked = state.value.contentEdit?.picked?.takeIf { it.pageIndex == pageIndex } ?: return
        // Checked again under the lane: a drag queued behind another, or an undo, must not edit a stale box or id.
        val held = { state.value.contentEdit?.picked == picked }
        when (mode) {
            DragMode.Move -> {
                val corner = draggedCorner(picked.bounds, from, to)
                when (picked) {
                    is ContentTarget.Image -> images.move(openDocument, picked.image, pageIndex, corner, held)
                    is ContentTarget.Path -> paths.move(openDocument, picked.path, pageIndex, corner, held)
                    is ContentTarget.Block -> Unit
                }
            }
            is DragMode.Resize -> {
                val rect = cornerResizedRect(picked.bounds, mode.corner, to, state.value.pageSizes.getOrNull(pageIndex))
                when (picked) {
                    is ContentTarget.Image -> images.resizeTo(openDocument, picked.image, rect, held)
                    is ContentTarget.Path -> paths.resizeTo(openDocument, picked.path, rect, held)
                    is ContentTarget.Block -> Unit
                }
            }
        }
    }

    /**
     * Whether a retype dialog opening now can say no save is needed between edits:
     * the core says no while nothing is queued (nothing to checkpoint), yet then no
     * edit needs a save first. Nothing to undo means nothing queued; isDirty would
     * not do, since a save here keeps the core's queue. Called with the lane held.
     */
    suspend fun canCheckpoint(document: PdfDocument): Boolean =
        !state.value.canUndoAnnotations || withContext(session.compute) { document.contentEditsCanCheckpoint() }

    /**
     * Lands an edit the core accepted on page [pageIndex]: the page re-renders,
     * Undo lights up — the edit sits in the shared log — and the page is read
     * again, so its outlines follow the core's word for what it now paints.
     * [spend] closes the dialog the edit came from, before Undo is refreshed;
     * [settled] runs once the page has been read again, before [status] is
     * shown — once the page has redrawn. Called with the document lane held.
     *
     * An edit on an item that already had an unsaved edit may have made the core
     * checkpoint, which renumbers every item on every page: then all the pages
     * read so far are read again and what the mode holds is dropped ([catchUp]),
     * before [settled] runs — so a [settled] that looks at the selection finds none.
     */
    suspend fun landed(document: PdfDocument, pageIndex: Int, status: UiText, spend: () -> Unit = {}, settled: () -> Unit = {}) {
        layout.markRedrawn()
        state.value = state.value.copy(isDirty = true, revision = state.value.revision + 1)
        spend()
        annotations.refresh(document)
        val redrawn = layout.redraw(document)
        if (checkpointed(document)) catchUp(document, pageIndex) else read(document, pageIndex)
        settled()
        if (redrawn) state.value = state.value.copy(status = status)
    }

    /**
     * Re-reads every page already read, after an undo or redo — neither says
     * which item it changed. Called with the document lane held.
     */
    suspend fun reread(document: PdfDocument) {
        val mode = state.value.contentEdit ?: return
        state.value = state.value.copy(contentEdit = mode.withoutHeldItems())
        for (pageIndex in mode.blocks.keys) read(document, pageIndex)
    }

    /**
     * Whether the core swapped the base the pages were read from since they were —
     * a checkpoint, which an accepted edit may have taken. One question to the
     * core per landed edit; false before anything was read.
     */
    private suspend fun checkpointed(document: PdfDocument): Boolean {
        val known = baseGeneration ?: return false
        return withContext(session.compute) { document.contentBaseGeneration() } != known
    }

    /**
     * Reads again every page already read, and [pageIndex] too: after a checkpoint
     * their ids describe a parse that is gone, so an edit built from them would go
     * to the core by its alias, once, at best. What the mode held is dropped — the
     * selection with it; re-resolving it would mean matching old items to new by
     * geometry, and a wrong match moves the wrong thing. Called with the lane held.
     */
    private suspend fun catchUp(document: PdfDocument, pageIndex: Int) {
        val mode = state.value.contentEdit ?: return
        state.value = state.value.copy(contentEdit = mode.withoutHeldItems())
        for (page in mode.blocks.keys + pageIndex) read(document, page)
    }

    /**
     * The mode without the block, image or path it holds as it was read: an open
     * dialog, an armed move, a replacement picker, a selection, a pick — each may no
     * longer be there, or be numbered differently. An armed insert and its dialog
     * hold only a spot on a page, which survives.
     */
    private fun ContentEditState.withoutHeldItems() =
        copy(editor = null, resizer = null, shaper = null, moving = null, replacingImage = null, selection = null, picked = null)

    /**
     * Page [pageIndex]'s content as the mode last read it, reading it first if
     * it has not; null when the core refused or the mode closed. Called with
     * the document lane held.
     */
    suspend fun contentOf(document: PdfDocument, pageIndex: Int): PageContent? {
        val mode = state.value.contentEdit
        val known = mode?.blocks?.get(pageIndex)?.let { blocks -> PageContent(emptyList(), mode.images[pageIndex].orEmpty(), mode.paths[pageIndex].orEmpty(), blocks) }
        return known ?: read(document, pageIndex)
    }

    /**
     * Reads page [pageIndex]'s content into the mode and returns it; null when
     * the core refused, the mode closed or another document arrived meanwhile.
     * A refusal is kept as an empty page, so it is not asked again on every
     * scroll, and its reason is left in the status. Called with the document
     * lane held.
     */
    private suspend fun read(document: PdfDocument, pageIndex: Int): PageContent? {
        // The generation is asked in the same call as the read, so the pair cannot straddle a checkpoint.
        val (generation, result) = withContext(session.compute) { document.contentBaseGeneration() to document.pageContent(pageIndex) }
        val mode = state.value.contentEdit ?: return null
        if (session.document !== document) return null
        baseGeneration = generation
        return when (result) {
            is PdfCoreResult.Success -> result.value.also { content ->
                state.value = state.value.copy(
                    contentEdit = mode.copy(
                        blocks = mode.blocks + (pageIndex to content.blocks),
                        images = mode.images + (pageIndex to content.images),
                        paths = mode.paths + (pageIndex to content.paths),
                        picked = mode.picked?.let { if (it.pageIndex == pageIndex) it.reread(content) else it },
                    ),
                )
            }
            is PdfCoreResult.Failure -> {
                state.value = state.value.copy(
                    contentEdit = mode.copy(
                        blocks = mode.blocks + (pageIndex to emptyList()),
                        images = mode.images + (pageIndex to emptyList()),
                        paths = mode.paths + (pageIndex to emptyList()),
                        picked = mode.picked?.takeIf { it.pageIndex != pageIndex },
                    ),
                    status = userMessage(result.error),
                )
                null
            }
        }
    }
}
