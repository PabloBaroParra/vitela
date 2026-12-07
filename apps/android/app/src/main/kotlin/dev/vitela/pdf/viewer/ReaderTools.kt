package dev.vitela.pdf.viewer

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.vitela.pdf.R
import dev.vitela.pdf.ui.components.ToolTile
import dev.vitela.pdf.ui.theme.ToolHue

/** The bottom sheet-like card every mode's tools sit in, edge to edge above the navigation bar. */
@Composable
@OptIn(ExperimentalLayoutApi::class)
private fun ToolTray(title: String, sidePanel: Boolean, content: @Composable () -> Unit) {
    Surface(
        color = MaterialTheme.colorScheme.surface,
        shape = MaterialTheme.shapes.large.copy(bottomStart = MaterialTheme.shapes.small.bottomStart, bottomEnd = MaterialTheme.shapes.small.bottomEnd),
        shadowElevation = 6.dp,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(modifier = Modifier.navigationBarsPadding().padding(top = 14.dp, bottom = 10.dp)) {
            Text(title, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(horizontal = 16.dp))
            if (sidePanel) FlowRow(
                modifier = Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 10.dp),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) { content() }
            else Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()).padding(PaddingValues(horizontal = 12.dp, vertical = 10.dp)),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) { content() }
        }
    }
}

/**
 * A tile of one of the reader's trays. Each tray is an enum, so its entries
 * are the tiles it shows, in order, and its composable must say what each one
 * does. A tray never shows two tiles with the same icon: on a phone the label
 * under a tile is small, and the icon is what is recognised first.
 */
internal interface TrayTile {
    @get:StringRes val label: Int
    @get:DrawableRes val icon: Int
}

/** Read mode's shortcuts. */
internal enum class QuickTile(override val label: Int, override val icon: Int) : TrayTile {
    EditText(R.string.reader_tool_edit_text, R.drawable.ic_shell_text),
    Highlight(R.string.reader_tool_highlight, R.drawable.ic_shell_highlight),
    Sign(R.string.reader_tool_sign, R.drawable.ic_shell_sign),
    Organize(R.string.reader_tool_organize, R.drawable.ic_shell_organize),
    Compress(R.string.reader_tool_compress, R.drawable.ic_shell_compress),
    Comments(R.string.reader_tool_comments, R.drawable.ic_shell_comments),
}

/**
 * Edit mode: content editing, then the annotation tools, then the page-level
 * tools. [tool] is the annotation tool a tile arms by itself; Stamp and Paste
 * arm theirs only once an image is in hand. A [contentOnly] tile shows while
 * Edit text is on.
 */
internal enum class EditTile(override val label: Int, override val icon: Int, val tool: AnnotationTool? = null, val contentOnly: Boolean = false) : TrayTile {
    EditText(R.string.reader_tool_edit_text, R.drawable.ic_shell_text),
    AddText(R.string.reader_tool_add_text, R.drawable.ic_tool_add_text, contentOnly = true),
    AddImage(R.string.reader_tool_add_image, R.drawable.ic_shell_image, contentOnly = true),
    // Named and drawn apart from Paste, which stamps the system clipboard's picture: this puts down what Copy or Cut held.
    PasteContent(R.string.reader_tool_paste_content, R.drawable.ic_tool_paste_content, contentOnly = true),
    Select(R.string.reader_tool_select, R.drawable.ic_shell_select, AnnotationTool.Pointer),
    Highlight(R.string.reader_tool_highlight, R.drawable.ic_shell_highlight, AnnotationTool.Highlight),
    Underline(R.string.reader_tool_underline, R.drawable.ic_shell_underline, AnnotationTool.Underline),
    Strikeout(R.string.reader_tool_strikeout, R.drawable.ic_shell_strikeout, AnnotationTool.Strikeout),
    Draw(R.string.reader_tool_draw, R.drawable.ic_shell_ink, AnnotationTool.Ink),
    Shape(R.string.reader_tool_shape, R.drawable.ic_shell_shape, AnnotationTool.Shape),
    Note(R.string.reader_tool_note, R.drawable.ic_shell_comments, AnnotationTool.TextNote),
    TextBox(R.string.reader_tool_text_box, R.drawable.ic_tool_text_box, AnnotationTool.FreeText),
    Stamp(R.string.reader_tool_stamp, R.drawable.ic_tool_stamp),
    Paste(R.string.reader_tool_paste, R.drawable.ic_tool_paste_image),
    Organize(R.string.reader_tool_organize, R.drawable.ic_shell_organize),
    Watermark(R.string.reader_tool_watermark, R.drawable.ic_tool_watermark),
}

/** Sign mode: fill the document's form, draw a signature onto a page, or sign it with a certificate. */
internal enum class SignTile(override val label: Int, override val icon: Int) : TrayTile {
    FillForms(R.string.reader_tool_fill_forms, R.drawable.ic_shell_edit),
    DrawSignature(R.string.reader_tool_draw_signature, R.drawable.ic_shell_ink),
    SignCertificate(R.string.reader_tool_sign_certificate, R.drawable.ic_shell_sign),
}

@Composable
private fun Tile(tile: TrayTile, tint: Color, onClick: () -> Unit, enabled: Boolean = true, selected: Boolean = false) =
    ToolTile(stringResource(tile.label), tile.icon, tint, onClick, enabled = enabled, selected = selected)

/** Read mode's shortcuts: each one switches to the mode that owns the tool, then arms it. */
internal data class QuickToolActions(
    val onEditText: () -> Unit,
    val onHighlight: () -> Unit,
    val onSign: () -> Unit,
    val onOrganize: () -> Unit,
    val onCompress: () -> Unit,
    val onComments: () -> Unit,
)

@Composable
internal fun QuickTools(state: ViewerState, controls: AnnotationControls, actions: QuickToolActions, sidePanel: Boolean = false) {
    val accent = MaterialTheme.colorScheme.primary
    ToolTray(stringResource(R.string.reader_tools_quick), sidePanel) {
        QuickTile.entries.forEach { tile ->
            when (tile) {
                QuickTile.EditText -> Tile(tile, accent, actions.onEditText)
                QuickTile.Highlight -> Tile(tile, ToolHue.Annotate, actions.onHighlight, enabled = controls.canCreate)
                QuickTile.Sign -> Tile(tile, ToolHue.Sign, actions.onSign)
                QuickTile.Organize -> Tile(tile, ToolHue.Organize, actions.onOrganize)
                QuickTile.Compress -> Tile(tile, ToolHue.Compress, actions.onCompress, enabled = !state.compressRunning)
                QuickTile.Comments -> Tile(tile, accent, actions.onComments)
            }
        }
    }
}

/** What the Edit tray's tiles do. Undo and Redo are in the title bar. [onDisarmTool] puts an armed tool down. */
internal data class EditToolActions(
    val onTool: (AnnotationTool) -> Unit,
    val onDisarmTool: () -> Unit,
    val onChooseStamp: () -> Unit,
    val onPasteStamp: () -> Unit,
    val onOrganize: () -> Unit,
    val onWatermark: () -> Unit,
    val contentEdit: ContentEditActions,
)

@Composable
internal fun EditTools(state: ViewerState, controls: AnnotationControls, actions: EditToolActions, sidePanel: Boolean = false) {
    val accent = MaterialTheme.colorScheme.primary
    val armed = state.activeAnnotationTool
    val content = state.contentEdit
    ToolTray(stringResource(if (content != null) R.string.reader_tools_edit_content else R.string.reader_tools_edit), sidePanel) {
        EditTile.entries.filter { content != null || !it.contentOnly }.forEach { tile ->
            when (tile) {
                EditTile.EditText -> Tile(tile, accent, actions.contentEdit.onToggle, selected = content != null)
                EditTile.AddText -> Tile(tile, accent, actions.contentEdit.onAddText, selected = content?.adding == ContentAddition.Text)
                EditTile.AddImage -> Tile(tile, accent, actions.contentEdit.onAddImage, selected = content?.adding is ContentAddition.Image)
                EditTile.PasteContent -> Tile(tile, accent, actions.contentEdit.onPasteContent, enabled = content?.hasClip == true, selected = content?.adding == ContentAddition.Paste)
                EditTile.Select, EditTile.Highlight, EditTile.Underline, EditTile.Strikeout,
                EditTile.Draw, EditTile.Shape, EditTile.Note, EditTile.TextBox,
                -> {
                    val tool = requireNotNull(tile.tool)
                    // Tapping the armed tool's own tile puts it down, now that a marking tool stays armed.
                    Tile(tile, ToolHue.Annotate, { actions.onTool(tileTool(armed, tool)) }, enabled = controls.canCreate, selected = armed == tool && tool != AnnotationTool.Pointer)
                }
                // Armed only once an image is chosen, so the tile opens the picker — unless its stamp is already armed.
                EditTile.Stamp -> {
                    val stampArmed = stampTileArmed(state)
                    Tile(tile, ToolHue.Annotate, if (stampArmed) actions.onDisarmTool else actions.onChooseStamp, enabled = controls.canCreate, selected = stampArmed)
                }
                EditTile.Paste -> Tile(tile, ToolHue.Annotate, actions.onPasteStamp, enabled = controls.canCreate)
                EditTile.Organize -> Tile(tile, ToolHue.Organize, actions.onOrganize)
                // Page content, like Edit text: the permission is asked when it opens.
                EditTile.Watermark -> Tile(tile, accent, actions.onWatermark, enabled = state.pageCount > 0, selected = state.watermark != null)
            }
        }
    }
}

/** What the Sign tray's tiles do. [onDisarmTool] puts down a signature waiting for its tap. */
internal data class SignToolActions(
    val onFormFields: () -> Unit,
    val onDrawSignature: () -> Unit,
    val onDisarmTool: () -> Unit,
    val onSign: () -> Unit,
)

@Composable
internal fun SignTools(state: ViewerState, controls: AnnotationControls, actions: SignToolActions, sidePanel: Boolean = false) {
    ToolTray(stringResource(R.string.reader_tools_sign), sidePanel) {
        SignTile.entries.forEach { tile ->
            when (tile) {
                SignTile.FillForms -> Tile(tile, MaterialTheme.colorScheme.primary, actions.onFormFields, selected = state.formFields != null)
                SignTile.DrawSignature -> {
                    val signatureArmed = signatureTileArmed(state)
                    Tile(tile, ToolHue.Sign, if (signatureArmed) actions.onDisarmTool else actions.onDrawSignature, enabled = controls.canCreate, selected = signatureArmed)
                }
                SignTile.SignCertificate -> Tile(tile, ToolHue.Sign, actions.onSign, enabled = !state.signRunning)
            }
        }
    }
}
