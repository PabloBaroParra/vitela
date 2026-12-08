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
internal enum class BackAction { CloseOrganize, DisarmTool, ClearSelection, ExitImmersive, CloseSearch, CloseContentEdit, CloseFormFields, LeaveDocument }

/** The handler of each [BackAction]. */
internal class BackActions(
    val onCloseOrganize: () -> Unit,
    val onDisarmTool: () -> Unit,
    val onClearSelection: () -> Unit,
    val onCloseSearch: () -> Unit,
    val onCloseContentEdit: () -> Unit,
    val onCloseFormFields: () -> Unit,
    val onLeaveDocument: () -> Unit,
    val onExitImmersive: () -> Unit,
) {
    fun run(action: BackAction) = when (action) {
        BackAction.CloseOrganize -> onCloseOrganize()
        BackAction.DisarmTool -> onDisarmTool()
        BackAction.ClearSelection -> onClearSelection()
        BackAction.ExitImmersive -> onExitImmersive()
        BackAction.CloseSearch -> onCloseSearch()
        BackAction.CloseContentEdit -> onCloseContentEdit()
        BackAction.CloseFormFields -> onCloseFormFields()
        BackAction.LeaveDocument -> onLeaveDocument()
    }
}

/** Whether something on the page is selected: text, an annotation, or page content — several items, or one picked image or shape. */
internal fun hasSelection(state: ViewerState): Boolean =
    state.textSelection != null || state.selectedAnnotationId != null || state.contentEdit?.selection != null || state.contentEdit?.picked != null

/**
 * Back cancels before it leaves: over the page grid it returns to the reader;
 * otherwise it puts down an armed tool, then lets go of a selection, then
 * brings back the chrome full-screen reading hid — search and the panels
 * below are under it — then closes search, Edit content or the form panel,
 * and only then leaves the
 * document — a press meant to drop the highlighter must never close the file
 * instead. The grid comes first because it hides everything the later steps
 * would act on. Null while the document cannot be left, as its close button is.
 */
internal fun backAction(state: ViewerState, searchOpen: Boolean): BackAction? = when {
    !documentCloseEnabled(state) -> null
    state.organize != null -> BackAction.CloseOrganize
    armedSource(state) != null -> BackAction.DisarmTool
    hasSelection(state) -> BackAction.ClearSelection
    state.immersive -> BackAction.ExitImmersive
    searchOpen -> BackAction.CloseSearch
    state.contentEdit != null -> BackAction.CloseContentEdit
    state.formFields != null -> BackAction.CloseFormFields
    else -> BackAction.LeaveDocument
}

/**
 * Full-screen reading is for the pages: there must be some, and the grid is
 * not them. Not while Edit content, the Form fields panel or a selection is
 * open either: each reports through the status line full screen hides.
 */
internal fun immersiveAvailable(state: ViewerState): Boolean =
    state.pageCount > 0 && state.organize == null && state.contentEdit == null && state.formFields == null &&
        state.selectedAnnotationId == null && state.textSelection == null

/**
 * Whether a tap on a page hides or brings back the chrome. Only the Read
 * tab's ([readTab]) leftover tap may: nothing armed, nothing selected, no
 * mode open ([immersiveAvailable]), and the tap itself [consumed] nothing.
 */
internal fun chromeToggleOnTap(state: ViewerState, consumed: Boolean, readTab: Boolean = true): Boolean =
    !consumed && readTab && immersiveAvailable(state) && state.activeAnnotationTool == AnnotationTool.Pointer

/** The page grid replaces the reader, so tabs that change what a page tap does have nothing to act on. */
internal fun modeBarVisible(state: ViewerState): Boolean = state.organize == null

/** No document has pages, so the reader has nothing to show: Home takes the screen instead. */
internal fun showsHome(state: ViewerState): Boolean = state.pageCount == 0

/** The current page as the user counts it, from one. */
internal fun pageNumber(state: ViewerState): Int = state.pageIndex + 1
