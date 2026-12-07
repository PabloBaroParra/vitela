package dev.vitela.pdf.viewer

import dev.vitela.pdf.R
import dev.vitela.pdf.core.NewFormField
import dev.vitela.pdf.text.UiText

/** Which feature the next page gesture belongs to, when it is not the reader's own scroll, tap or selection. */
internal enum class ArmedSource { FormField, ContentMove, ContentInsert, AnnotationTool }

/**
 * What a gesture on a page will do right now, in the order the page itself
 * asks: an armed field first, then Edit content, then the annotation tool.
 * Edit content claims every tap, so a tool left armed under it is not armed
 * as far as the page is concerned. Null over the page grid, which has no page
 * to act on.
 */
internal fun armedSource(state: ViewerState): ArmedSource? {
    val content = state.contentEdit
    return when {
        state.organize != null -> null
        state.formFields?.armed != null -> ArmedSource.FormField
        content?.moving != null -> ArmedSource.ContentMove
        content?.adding != null -> ArmedSource.ContentInsert
        content != null -> null
        state.activeAnnotationTool != AnnotationTool.Pointer -> ArmedSource.AnnotationTool
        else -> null
    }
}

/** What puts each [ArmedSource] down: the banner's Cancel and Back both go through here. */
internal class ArmedCancelActions(
    val onFormField: () -> Unit,
    val onContentMove: () -> Unit,
    val onContentInsert: () -> Unit,
    val onAnnotationTool: () -> Unit,
) {
    fun run(source: ArmedSource) = when (source) {
        ArmedSource.FormField -> onFormField()
        ArmedSource.ContentMove -> onContentMove()
        ArmedSource.ContentInsert -> onContentInsert()
        ArmedSource.AnnotationTool -> onAnnotationTool()
    }
}

/** Whether the Stamp tile's image is the one armed, so a second tap on it puts the stamp down. */
internal fun stampTileArmed(state: ViewerState): Boolean = state.activeAnnotationTool == AnnotationTool.Stamp && !state.armedStampIsSignature

/** Whether a drawn signature is the image armed, so a second tap on Draw signature puts it down. */
internal fun signatureTileArmed(state: ViewerState): Boolean = state.activeAnnotationTool == AnnotationTool.Stamp && state.armedStampIsSignature

/**
 * The longest hint the banner shows whole: two lines of small text beside
 * Cancel on a 411 dp phone hold about 85 characters, less whatever a word
 * wrap wastes. Past it the banner ends the hint in an ellipsis.
 */
internal const val ARMED_HINT_MAX_CHARS = 70

/** The armed tool's name and a short hint saying what the next gesture does. */
internal data class ArmedBanner(val title: UiText, val hint: UiText)

/** The banner for whatever [armedSource] finds armed; null while nothing is. */
internal fun armedBanner(state: ViewerState): ArmedBanner? = when (armedSource(state)) {
    ArmedSource.FormField -> state.formFields?.let(::formFieldBanner)
    ArmedSource.ContentMove -> state.contentEdit?.moving?.let(::contentMoveBanner)
    ArmedSource.ContentInsert -> state.contentEdit?.adding?.let(::contentInsertBanner)
    ArmedSource.AnnotationTool -> annotationToolBanner(state.activeAnnotationTool, state.armedStampIsSignature)
    null -> null
}

/**
 * Whether [tool] waits for another gesture after one lands. Marks and strokes
 * come in runs — several lines highlighted, a drawing of many strokes — so
 * their tools stay armed until the reader puts them down. A note, a text box
 * or a stamp is one thing put in one place, and each of the first two opens a
 * dialog: left armed, the tap that dismisses it would start another.
 */
internal fun staysArmed(tool: AnnotationTool): Boolean = when (tool) {
    AnnotationTool.Highlight, AnnotationTool.Underline, AnnotationTool.Strikeout, AnnotationTool.Ink, AnnotationTool.Shape -> true
    AnnotationTool.Pointer, AnnotationTool.TextNote, AnnotationTool.Stamp, AnnotationTool.FreeText -> false
}

/** The tool a tap on [tapped]'s tile arms: tapping the armed tool's own tile puts it down. */
internal fun tileTool(armed: AnnotationTool, tapped: AnnotationTool): AnnotationTool =
    if (tapped == armed) AnnotationTool.Pointer else tapped

private fun text(id: Int): UiText = UiText.Resource(id)

private fun annotationToolBanner(tool: AnnotationTool, signature: Boolean): ArmedBanner? = when (tool) {
    AnnotationTool.Pointer -> null
    AnnotationTool.Highlight -> ArmedBanner(text(R.string.reader_tool_highlight), text(R.string.reader_armed_hint_mark))
    AnnotationTool.Underline -> ArmedBanner(text(R.string.reader_tool_underline), text(R.string.reader_armed_hint_mark))
    AnnotationTool.Strikeout -> ArmedBanner(text(R.string.reader_tool_strikeout), text(R.string.reader_armed_hint_mark))
    AnnotationTool.Ink -> ArmedBanner(text(R.string.reader_tool_draw), text(R.string.reader_armed_hint_draw))
    AnnotationTool.Shape -> ArmedBanner(text(R.string.reader_tool_shape), text(R.string.reader_armed_hint_shape))
    AnnotationTool.TextNote -> ArmedBanner(text(R.string.reader_tool_note), text(R.string.reader_armed_hint_note))
    AnnotationTool.FreeText -> ArmedBanner(text(R.string.reader_tool_text_box), text(R.string.reader_armed_hint_text_box))
    AnnotationTool.Stamp ->
        if (signature) ArmedBanner(text(R.string.reader_armed_signature), SIGNATURE_STAMP_PROMPT)
        else ArmedBanner(text(R.string.reader_tool_stamp), text(R.string.status_stamp_prompt))
}

// The title already names what is added or moved, so one short hint serves each kind: the status line's
// own prompts repeat the name and run past the banner's two lines in Spanish.
private fun contentInsertBanner(adding: ContentAddition): ArmedBanner {
    val title = when (adding) {
        ContentAddition.Text -> R.string.reader_tool_add_text
        is ContentAddition.Image -> R.string.reader_tool_add_image
        ContentAddition.Paste -> R.string.reader_tool_paste_content
    }
    return ArmedBanner(text(title), text(R.string.reader_armed_hint_insert))
}

private fun contentMoveBanner(moving: ContentTarget): ArmedBanner {
    val title = when (moving) {
        is ContentTarget.Block -> R.string.reader_armed_move_text
        is ContentTarget.Image -> R.string.reader_armed_move_image
        is ContentTarget.Path -> R.string.reader_armed_move_shape
    }
    return ArmedBanner(text(title), UiText.Resource(R.string.reader_armed_hint_move, moving.pageIndex + 1))
}

private fun formFieldBanner(panel: FormFieldsState): ArmedBanner? {
    val title = when (val armed = panel.armed) {
        is FormFieldTap.Place -> when (armed.kind) {
            NewFormField.Text -> R.string.form_kind_text
            NewFormField.Checkbox -> R.string.form_kind_checkbox
            NewFormField.RadioGroup -> R.string.form_kind_radio_group
            NewFormField.Dropdown -> R.string.form_kind_dropdown
        }
        is FormFieldTap.Move -> R.string.reader_armed_move_field
        null -> return null
    }
    // The panel's own notice already words the tap; a moved field that is gone has none.
    return ArmedBanner(text(title), formFieldsNotice(panel) ?: return null)
}
