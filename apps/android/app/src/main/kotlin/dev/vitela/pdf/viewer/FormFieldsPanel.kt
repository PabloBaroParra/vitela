package dev.vitela.pdf.viewer

import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import dev.vitela.pdf.R
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.FieldTextStyle
import dev.vitela.pdf.core.FormField
import dev.vitela.pdf.core.FormFieldKind
import dev.vitela.pdf.core.FormFieldValue
import dev.vitela.pdf.core.NewFormField
import dev.vitela.pdf.text.resolve

/** What the Form fields panel can ask of the ViewModel; one value so the screen's parameter list stays short. */
internal class FormFieldActions(
    val onToggle: () -> Unit,
    /** documentId, fieldId, value: the document is the one the row was built for. */
    val onFill: (Long, Long, FormFieldValue) -> Unit,
    /** Arms what the next page tap does, or disarms with null. */
    val onArm: (FormFieldTap?) -> Unit,
    /** pageIndex, point: a page tap while a placement or a move is armed. */
    val onPageTap: (Int, AnnotationPoint) -> Unit,
    /** documentId, fieldId, width, height in points; NaN for a size that was not a number. */
    val onResize: (Long, Long, Double, Double) -> Unit,
    /** documentId, fieldId: deletes the field, one undo step. */
    val onDelete: (Long, Long) -> Unit,
    /** documentId, fieldId, name as typed: the ViewModel trims and validates it. */
    val onRename: (Long, Long, String) -> Unit,
    /** documentId, fieldId, the field's whole new style; NaN size for one that was not a number. */
    val onRestyle: (Long, Long, FieldTextStyle) -> Unit,
    /** documentId, fieldId, the box a corner drag of the field armed for a move left it with. */
    val onResizeTo: (Long, Long, AnnotationRect) -> Unit = { _, _, _ -> },
    /** documentId, fieldId: a row took focus, so its field is the highlighted one. */
    val onFocus: (Long, Long) -> Unit = { _, _ -> },
    /** The row a page tap asked for is scrolled to and focused. */
    val onFocusRequestConsumed: () -> Unit = {},
)

/**
 * Form fields: one row per field, below the reader so the page being filled
 * stays in sight. Each row is built so it cannot *offer* an invalid value — a
 * capped length, the real options — and the core still validates what arrives.
 *
 * A text row commits on Done and when it loses focus, never per keystroke: one
 * fill is one undo step and one preview rebuild.
 *
 * When the document lets fields be created, a row of chips arms a placement and
 * each field's Move arms a move; the page tap that follows is the edit. Delete
 * removes a field at once, undoably. Each field's name, font, size, text color
 * and dimensions are set under it; a typed one commits when focus leaves it.
 *
 * A tap on a field on the page that is typed into or picked from a list asks
 * for its row ([FormFieldsState.focusRequest]): the list scrolls to it and the
 * row takes focus — a closed dropdown opens. The highlighted row is the
 * page's strongly outlined field; a row taking focus, or a box ticked here,
 * makes its field that one and scrolls the reader to it when it is off screen.
 */
@Composable
internal fun FormFieldsPanel(panel: FormFieldsState, documentId: Long, actions: FormFieldActions, modifier: Modifier = Modifier) {
    val fill = { fieldId: Long, value: FormFieldValue -> actions.onFill(documentId, fieldId, value) }
    val focusManager = LocalFocusManager.current
    // A hardware Enter in a typed box parks focus on the title: see releaseFocusOnEnter.
    val parking = remember { FocusRequester() }
    val listState = rememberLazyListState()
    // Scrolled first, so the row is composed to take the focus it is asked for; answered once there.
    LaunchedEffect(panel.focusRequest) {
        val id = panel.focusRequest ?: return@LaunchedEffect
        val index = panel.fields.indexOfFirst { it.id == id }
        if (index >= 0) listState.animateScrollToItem(index)
        actions.onFocusRequestConsumed()
    }
    CompositionLocalProvider(LocalFocusParking provides parking) {
        Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    stringResource(R.string.form_title),
                    style = MaterialTheme.typography.titleMedium,
                    modifier = Modifier.weight(1f).focusRequester(parking).focusable(),
                )
                // Focus leaves first, so a field still being typed in commits
                // while the panel is there to take it.
                TextButton(onClick = { focusManager.clearFocus(); actions.onToggle() }) { Text(stringResource(R.string.dialog_close)) }
            }
            formFieldsNotice(panel)?.let { Text(it.resolve(), style = MaterialTheme.typography.bodyMedium) }
            if (panel.authoringAllowed) PlaceFieldChips(panel.armed, actions.onArm)
            LazyColumn(state = listState, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                // Keyed by document too: a row's remembered draft must not survive into another file's field of the same id.
                items(panel.fields, key = { "$documentId:${it.id}" }) { field ->
                    val highlighted = field.id == panel.focusedFieldId
                    Column(
                        modifier = Modifier
                            .then(if (highlighted) Modifier.border(2.dp, MaterialTheme.colorScheme.primary, RoundedCornerShape(8.dp)).padding(4.dp) else Modifier)
                            .onFocusChanged { if (it.hasFocus) actions.onFocus(documentId, field.id) },
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(modifier = Modifier.weight(1f)) {
                                FormFieldRow(field, panel.fillAllowed, focusNow = field.id == panel.focusRequest) { id, value ->
                                    // A box ticked or a button chosen here is the highlighted field too.
                                    actions.onFocus(documentId, id)
                                    fill(id, value)
                                }
                            }
                            if (panel.authoringAllowed) {
                                val move = FormFieldTap.Move(field.id, field.pageIndex)
                                val moving = panel.armed == move
                                TextButton(onClick = { actions.onArm(if (moving) null else move) }) { Text(if (moving) stringResource(R.string.dialog_cancel) else stringResource(R.string.dialog_move)) }
                                // No confirmation: Undo brings the field back, as with a deleted image.
                                TextButton(onClick = { actions.onDelete(documentId, field.id) }) { Text(stringResource(R.string.dialog_delete)) }
                            }
                        }
                        if (panel.authoringAllowed) {
                            FieldNameBox(field.name) { actions.onRename(documentId, field.id, it) }
                            FieldStyleRow(field.style) { actions.onRestyle(documentId, field.id, it) }
                            FieldSizeRow(field.rect) { width, height -> actions.onResize(documentId, field.id, width, height) }
                        }
                    }
                }
            }
        }
    }
}

/**
 * A field's width and height in points. Both commit together when focus
 * leaves the pair, so typing a width is not two edits; a size the field
 * already has costs nothing. Done lets focus go rather than committing itself:
 * one way to commit, so Done and the focus loss after it cannot queue the same
 * resize twice before the core has answered the first.
 */
@Composable
private fun FieldSizeRow(rect: AnnotationRect, resize: (Double, Double) -> Unit) {
    // Re-seeded when the core's rect changes under the row: an undo, a move, a clamp to the page.
    var width by remember(rect) { mutableStateOf(pointsText(rect.width)) }
    var height by remember(rect) { mutableStateOf(pointsText(rect.height)) }
    val commit = { resize(typedPoints(width), typedPoints(height)) }
    var focused by remember { mutableStateOf(false) }
    // Focus is watched on the pair, so moving from Width to Height is not a commit.
    Row(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier.onFocusChanged {
            if (focused && !it.hasFocus) commit()
            focused = it.hasFocus
        },
    ) {
        SizeBox(stringResource(R.string.dialog_width), width, { width = it }, Modifier.weight(1f))
        SizeBox(stringResource(R.string.dialog_height), height, { height = it }, Modifier.weight(1f))
    }
}

@Composable
private fun SizeBox(label: String, value: String, onValueChange: (String) -> Unit, modifier: Modifier) {
    val focusManager = LocalFocusManager.current
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { focusManager.clearFocus() }),
        modifier = modifier.releaseFocusOnEnter(),
    )
}

/** One chip per kind of field; the armed one shows selected, and choosing it again disarms. */
@Composable
private fun PlaceFieldChips(armed: FormFieldTap?, onArm: (FormFieldTap?) -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.horizontalScroll(rememberScrollState())) {
        listOf(
            NewFormField.Text to stringResource(R.string.form_kind_text),
            NewFormField.Checkbox to stringResource(R.string.form_kind_checkbox),
            NewFormField.RadioGroup to stringResource(R.string.form_kind_radio_group),
            NewFormField.Dropdown to stringResource(R.string.form_kind_dropdown),
        ).forEach { (kind, label) ->
            val place = FormFieldTap.Place(kind)
            val selected = armed == place
            FilterChip(selected = selected, onClick = { onArm(if (selected) null else place) }, label = { Text(label) })
        }
    }
}

/**
 * One field's control. [focusNow] is a page tap asking for this row: the
 * control takes focus, and a closed dropdown opens.
 */
@Composable
private fun FormFieldRow(field: FormField, enabled: Boolean, focusNow: Boolean, fill: (Long, FormFieldValue) -> Unit) {
    val requester = remember { FocusRequester() }
    var menuOpen by remember { mutableStateOf(false) }
    LaunchedEffect(focusNow) {
        if (!focusNow) return@LaunchedEffect
        // A disabled control cannot take focus; the highlight still shows the row.
        runCatching { requester.requestFocus() }
        if ((field.kind as? FormFieldKind.Dropdown)?.editable == false && enabled) menuOpen = true
    }
    when (val kind = field.kind) {
        is FormFieldKind.Text -> CommitOnLeaveField(
            label = field.name,
            value = (field.value as? FormFieldValue.Text)?.text.orEmpty(),
            enabled = enabled && !kind.readOnly,
            multiline = kind.multiline,
            maxLength = kind.maxLength,
            requester = requester,
        ) { fill(field.id, FormFieldValue.Text(it)) }
        FormFieldKind.Checkbox -> {
            val checked = (field.value as? FormFieldValue.Checked)?.checked == true
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth().focusRequester(requester).toggleable(checked, enabled, Role.Checkbox) { fill(field.id, FormFieldValue.Checked(it)) },
            ) {
                Checkbox(checked = checked, onCheckedChange = null, enabled = enabled)
                Text(field.name)
            }
        }
        is FormFieldKind.RadioGroup -> Column(Modifier.focusRequester(requester).focusable()) {
            Text(field.name, style = MaterialTheme.typography.labelLarge)
            val chosen = (field.value as? FormFieldValue.Choice)?.option
            kind.options.forEach { option ->
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.fillMaxWidth().selectable(option == chosen, enabled, Role.RadioButton) { fill(field.id, FormFieldValue.Choice(option)) },
                ) {
                    RadioButton(selected = option == chosen, onClick = null, enabled = enabled)
                    Text(option)
                }
            }
        }
        // An editable dropdown accepts text outside its options, so it is typed
        // into like a text field — the GTK and Windows shells' choice too.
        is FormFieldKind.Dropdown -> if (kind.editable) {
            CommitOnLeaveField(
                label = field.name,
                value = (field.value as? FormFieldValue.Choice)?.option.orEmpty(),
                enabled = enabled,
                placeholder = kind.options.joinToString(", "),
                requester = requester,
            ) { fill(field.id, editableChoice(it)) }
        } else {
            ChoiceMenu(field, kind.options, enabled, menuOpen, { menuOpen = it }, requester, fill)
        }
    }
}

/** A text field that commits what was typed when the reader leaves it, or presses Done on a single line. */
@Composable
private fun CommitOnLeaveField(
    label: String,
    value: String,
    enabled: Boolean,
    multiline: Boolean = false,
    maxLength: Int? = null,
    placeholder: String? = null,
    requester: FocusRequester? = null,
    commit: (String) -> Unit,
) {
    // Re-seeded when the core's value changes under the row: an undo, or a refused fill put back.
    var draft by remember(value) { mutableStateOf(value) }
    var focused by remember { mutableStateOf(false) }
    OutlinedTextField(
        value = draft,
        onValueChange = { draft = cappedText(it, maxLength) },
        label = { Text(label) },
        placeholder = placeholder?.let { { Text(it) } },
        enabled = enabled,
        singleLine = !multiline,
        keyboardOptions = KeyboardOptions(imeAction = if (multiline) ImeAction.Default else ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { commit(draft) }),
        modifier = Modifier.fillMaxWidth().then(if (requester != null) Modifier.focusRequester(requester) else Modifier).onFocusChanged {
            if (focused && !it.isFocused) commit(draft)
            focused = it.isFocused
        },
    )
}

@Composable
private fun ChoiceMenu(
    field: FormField,
    options: List<String>,
    enabled: Boolean,
    expanded: Boolean,
    onExpanded: (Boolean) -> Unit,
    requester: FocusRequester,
    fill: (Long, FormFieldValue) -> Unit,
) {
    Column {
        Text(field.name, style = MaterialTheme.typography.labelLarge)
        Box {
            OutlinedButton(onClick = { onExpanded(true) }, enabled = enabled, modifier = Modifier.focusRequester(requester)) {
                Text(choiceLabel(options, (field.value as? FormFieldValue.Choice)?.option).resolve())
            }
            DropdownMenu(expanded = expanded, onDismissRequest = { onExpanded(false) }) {
                // "Nothing chosen" is an entry the reader can pick, not a state
                // reachable only by never touching the menu.
                (listOf<String?>(null) + options).forEach { option ->
                    DropdownMenuItem(
                        text = { Text(option ?: FORM_NO_CHOICE.resolve()) },
                        onClick = {
                            onExpanded(false)
                            fill(field.id, FormFieldValue.Choice(option))
                        },
                    )
                }
            }
        }
    }
}
