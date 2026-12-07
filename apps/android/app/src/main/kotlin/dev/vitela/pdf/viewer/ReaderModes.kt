package dev.vitela.pdf.viewer

import androidx.annotation.StringRes
import dev.vitela.pdf.R

/**
 * The three tabs under the reader's title bar. Read is a plain reader; Edit
 * owns the annotation tools and content editing; Sign owns form filling and
 * certificate signing — the desktop shells' "Fill & Sign".
 */
internal enum class ReaderMode(@StringRes val label: Int) {
    Read(R.string.reader_mode_read),
    Edit(R.string.reader_mode_edit),
    Sign(R.string.reader_mode_sign),
}

/**
 * What leaving a mode must undo, so a tool armed in one tab never acts on a
 * page tap in another: a highlighter left armed under Read would turn every
 * scroll-and-tap into an annotation the user cannot see the tool for.
 */
internal data class ModeExit(val disarmTool: Boolean, val closeContentEdit: Boolean, val closeFormFields: Boolean) {
    companion object {
        val None = ModeExit(disarmTool = false, closeContentEdit = false, closeFormFields = false)
    }
}

internal fun modeExit(from: ReaderMode, to: ReaderMode, state: ViewerState): ModeExit {
    if (from == to) return ModeExit.None
    return ModeExit(
        // Sign arms a tool too: a drawn signature waits for its tap as an image stamp.
        disarmTool = from != ReaderMode.Read && state.activeAnnotationTool != AnnotationTool.Pointer,
        closeContentEdit = from == ReaderMode.Edit && state.contentEdit != null,
        closeFormFields = from == ReaderMode.Sign && state.formFields != null,
    )
}

/** What one press of Back does, listed in the order [backAction] tries them. */
internal enum class BackAction { CloseOrganize, DisarmTool, ClearSelection, CloseSearch, CloseContentEdit, CloseFormFields, LeaveDocument }

/** The handler of each [BackAction]. */
internal class BackActions(
    val onCloseOrganize: () -> Unit,
    val onDisarmTool: () -> Unit,
    val onClearSelection: () -> Unit,
    val onCloseSearch: () -> Unit,
    val onCloseContentEdit: () -> Unit,
    val onCloseFormFields: () -> Unit,
    val onLeaveDocument: () -> Unit,
) {
    fun run(action: BackAction) = when (action) {
        BackAction.CloseOrganize -> onCloseOrganize()
        BackAction.DisarmTool -> onDisarmTool()
        BackAction.ClearSelection -> onClearSelection()
        BackAction.CloseSearch -> onCloseSearch()
        BackAction.CloseContentEdit -> onCloseContentEdit()
        BackAction.CloseFormFields -> onCloseFormFields()
        BackAction.LeaveDocument -> onLeaveDocument()
    }
}

/** Whether something on the page is selected: text, an annotation, or page content. */
internal fun hasSelection(state: ViewerState): Boolean =
    state.textSelection != null || state.selectedAnnotationId != null || state.contentEdit?.selection != null

/**
 * Back cancels before it leaves: over the page grid it returns to the reader;
 * otherwise it puts down an armed tool, then lets go of a selection, then
 * closes search, Edit content or the form panel, and only then leaves the
 * document — a press meant to drop the highlighter must never close the file
 * instead. The grid comes first because it hides everything the later steps
 * would act on. Null while the document cannot be left, as its close button is.
 */
internal fun backAction(state: ViewerState, searchOpen: Boolean): BackAction? = when {
    !documentCloseEnabled(state) -> null
    state.organize != null -> BackAction.CloseOrganize
    armedSource(state) != null -> BackAction.DisarmTool
    hasSelection(state) -> BackAction.ClearSelection
    searchOpen -> BackAction.CloseSearch
    state.contentEdit != null -> BackAction.CloseContentEdit
    state.formFields != null -> BackAction.CloseFormFields
    else -> BackAction.LeaveDocument
}

/** The page grid replaces the reader, so tabs that change what a page tap does have nothing to act on. */
internal fun modeBarVisible(state: ViewerState): Boolean = state.organize == null

/** No document has pages, so the reader has nothing to show: Home takes the screen instead. */
internal fun showsHome(state: ViewerState): Boolean = state.pageCount == 0

/** The current page as the user counts it, from one. */
internal fun pageNumber(state: ViewerState): Int = state.pageIndex + 1
