package dev.vitela.pdf.viewer

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.vitela.pdf.R
import dev.vitela.pdf.ui.theme.Vitela

/** The title bar's buttons. [description] is what a screen reader says of an icon-only one; Done carries its own text. */
internal enum class TopBarAction(@StringRes val description: Int?) {
    Undo(R.string.reader_tool_undo),
    Redo(R.string.reader_tool_redo),
    /** Described by its state instead: Find while closed, Close search while open. */
    Search(null),
    Save(R.string.reader_save),
    More(R.string.reader_more_actions),
    Done(null);

    /**
     * Undo and Redo follow the shared edit log, whatever mode made the edit, and wait while the page grid is
     * busy: its cards are positions, which a history step would move under an edit still on its way.
     */
    fun enabled(state: ViewerState): Boolean = when (this) {
        Undo -> state.canUndoAnnotations && state.organize?.busy != true
        Redo -> state.canRedoAnnotations && state.organize?.busy != true
        else -> true
    }
}

/**
 * The narrowest bar that still fits the one-tap Save: back, five 48 dp
 * buttons and a few letters of the title. Below it Save is the one to go,
 * because the menu already carries it and nothing else carries Undo, Redo or
 * Search.
 */
internal const val TOP_BAR_SAVE_MIN_WIDTH_DP = 360f

/**
 * The narrowest bar that fits Search beside Save. On a phone five buttons
 * leave the title a dozen letters, so while there is something to save Search
 * moves into the menu: it is the one of the two that is not wanted at once.
 */
internal const val TOP_BAR_SEARCH_WITH_SAVE_MIN_WIDTH_DP = 480f

/**
 * The buttons after the title, in order, for a bar [widthDp] wide. Undo and
 * Redo are always among them: an edit made in any tab, or in the page grid,
 * is taken back from the same place.
 */
internal fun topBarActions(state: ViewerState, widthDp: Float): List<TopBarAction> = buildList {
    add(TopBarAction.Undo)
    add(TopBarAction.Redo)
    if (state.organize != null) {
        add(TopBarAction.Done)
        return@buildList
    }
    val save = state.isDirty && widthDp >= TOP_BAR_SAVE_MIN_WIDTH_DP
    if (!save || widthDp >= TOP_BAR_SEARCH_WITH_SAVE_MIN_WIDTH_DP) add(TopBarAction.Search)
    if (save) add(TopBarAction.Save)
    add(TopBarAction.More)
}

/** Whether the document menu carries Find text because the bar gave its button's place to Save. */
internal fun searchInMenu(state: ViewerState, widthDp: Float): Boolean =
    state.organize == null && TopBarAction.Search !in topBarActions(state, widthDp)

/**
 * The reader's title bar: the document name, an unsaved marker, undo and
 * redo, search, a one-tap save while there is something to save, and the
 * document menu — which takes search in on a phone while Save is showing. While the page grid is open the bar names it and offers
 * Done instead of search and the menu.
 */
@Composable
internal fun ReaderTopBar(
    state: ViewerState,
    widthDp: Float,
    searchOpen: Boolean,
    onSearchToggle: () -> Unit,
    onUndo: () -> Unit,
    onRedo: () -> Unit,
    onSave: () -> Unit,
    menu: DocumentMenuActions,
    onOrganizeDone: () -> Unit,
    onClose: () -> Unit,
) {
    var menuOpen by remember { mutableStateOf(false) }
    Row(
        modifier = Modifier.fillMaxWidth().statusBarsPadding().padding(4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(
            onClick = if (state.organize != null) onOrganizeDone else onClose,
            enabled = documentCloseEnabled(state),
        ) {
            Icon(painterResource(R.drawable.ic_shell_previous), contentDescription = stringResource(if (state.organize != null) R.string.reader_back else R.string.reader_back_home))
        }
        Column(modifier = Modifier.weight(1f).padding(start = 8.dp)) {
            Text(
                if (state.organize != null) stringResource(R.string.reader_organize_title) else state.title,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (state.isDirty) Text(stringResource(R.string.reader_unsaved), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        topBarActions(state, widthDp).forEach { action ->
            when (action) {
                TopBarAction.Undo -> TopBarIcon(action, R.drawable.ic_shell_undo, state, onUndo)
                TopBarAction.Redo -> TopBarIcon(action, R.drawable.ic_shell_redo, state, onRedo)
                TopBarAction.Search -> IconButton(onClick = onSearchToggle) {
                    Icon(painterResource(R.drawable.ic_shell_search), contentDescription = stringResource(if (searchOpen) R.string.reader_search_close else R.string.reader_search_find), tint = MaterialTheme.colorScheme.primary)
                }
                TopBarAction.Save -> TopBarIcon(action, R.drawable.ic_shell_save, state, onSave)
                TopBarAction.More -> Box {
                    IconButton(onClick = { menuOpen = true }) {
                        Icon(Icons.Filled.MoreVert, contentDescription = action.description?.let { stringResource(it) }, tint = MaterialTheme.colorScheme.primary)
                    }
                    DocumentMenu(
                        state,
                        expanded = menuOpen,
                        onDismiss = { menuOpen = false },
                        actions = menu,
                        search = if (searchInMenu(state, widthDp)) MenuSearch(searchOpen, onSearchToggle) else null,
                    )
                }
                TopBarAction.Done -> TextButton(onClick = onOrganizeDone) { Text(stringResource(R.string.reader_organize_done)) }
            }
        }
    }
}

/** An icon-only title bar button; a disabled one goes muted rather than disappearing, so the bar keeps its shape. */
@Composable
private fun TopBarIcon(action: TopBarAction, @DrawableRes icon: Int, state: ViewerState, onClick: () -> Unit) {
    val enabled = action.enabled(state)
    IconButton(onClick = onClick, enabled = enabled) {
        Icon(
            painterResource(icon),
            contentDescription = action.description?.let { stringResource(it) },
            tint = if (enabled) MaterialTheme.colorScheme.primary else Vitela.colors.muted,
        )
    }
}

/** Read / Edit / Sign as one segmented strip, the selected tab on a soft accent pill. */
@Composable
internal fun ModeTabs(mode: ReaderMode, onSelect: (ReaderMode) -> Unit) {
    Surface(
        shape = MaterialTheme.shapes.medium,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
        color = MaterialTheme.colorScheme.surface,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
    ) {
        Row(modifier = Modifier.padding(4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            ReaderMode.entries.forEach { entry ->
                val selected = entry == mode
                Surface(
                    onClick = { onSelect(entry) },
                    shape = MaterialTheme.shapes.small,
                    color = if (selected) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.surface,
                    modifier = Modifier.weight(1f),
                ) {
                    Row(
                        modifier = Modifier.padding(vertical = 10.dp),
                        horizontalArrangement = Arrangement.Center,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        val tint = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant
                        Icon(painterResource(entry.icon), contentDescription = null, tint = tint, modifier = Modifier.size(18.dp))
                        Text(stringResource(entry.label), color = tint, fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal, modifier = Modifier.padding(start = 8.dp))
                    }
                }
            }
        }
    }
}

internal val ReaderMode.icon: Int
    @DrawableRes get() = when (this) {
        ReaderMode.Read -> R.drawable.ic_tool_read
        ReaderMode.Edit -> R.drawable.ic_shell_edit
        ReaderMode.Sign -> R.drawable.ic_shell_sign
    }

/** Find text, with the hit counter and the step-through arrows on the same row. */
@Composable
internal fun SearchRow(state: ViewerState, onSearch: (String) -> Unit, onPrevious: () -> Unit, onNext: () -> Unit, onClose: () -> Unit) {
    var query by remember { mutableStateOf(state.searchQuery) }
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            placeholder = { Text(stringResource(R.string.reader_search_find)) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { onSearch(query) }),
            modifier = Modifier.weight(1f),
        )
        if (state.searchHits.isNotEmpty()) {
            Text("${state.searchIndex + 1}/${state.searchHits.size}", style = MaterialTheme.typography.labelMedium, modifier = Modifier.padding(horizontal = 6.dp))
        }
        IconButton(onClick = onPrevious, enabled = state.searchHits.isNotEmpty()) {
            Icon(painterResource(R.drawable.ic_shell_previous), contentDescription = stringResource(R.string.reader_search_previous))
        }
        IconButton(onClick = onNext, enabled = state.searchHits.isNotEmpty()) {
            Icon(painterResource(R.drawable.ic_shell_next), contentDescription = stringResource(R.string.reader_search_next))
        }
        IconButton(onClick = onClose) { Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.reader_search_close)) }
    }
}
