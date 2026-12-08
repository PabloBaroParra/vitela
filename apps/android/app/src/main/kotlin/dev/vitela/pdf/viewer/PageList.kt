package dev.vitela.pdf.viewer

import androidx.compose.foundation.Image
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitTouchSlopOrCancellation
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.draganddrop.DragAndDropEvent
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import dev.vitela.pdf.R
import kotlin.math.roundToInt
import dev.vitela.pdf.core.PageSize
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

private val PAGE_GAP = 12.dp

/** What a PDF page is before anything is drawn on it: shown while a pinch uncovers a page with nothing to show yet. */
private val BLANK_PAGE_COLOR = Color.White

/**
 * The continuous reader: every page of the document is a slot in one scrolling
 * list, rasterized only while it is near the viewport.
 *
 * Rows contain one page or a two-page spread. Slots are laid out from the page's
 * media box *before* anything is rendered, so the list never resizes under the
 * user's thumb when a render lands. And [onPositionChanged] is the only thing
 * that triggers rendering, which is what keeps the resident bitmap set
 * bounded — see [CACHE_PAGES].
 */
@Composable
internal fun PageList(
    state: ViewerState,
    onPositionChanged: (ReaderPosition) -> Unit,
    onScrollTargetConsumed: () -> Unit,
    onAnnotationRevealConsumed: () -> Unit,
    onAnnotationGesture: (Int, AnnotationPoint, AnnotationPoint, List<AnnotationPoint>, Double) -> Unit,
    textSelection: TextSelectionGestures,
    selectionActions: SelectionActions,
    contentEdit: ContentEditActions,
    onFormFieldTap: (Int, AnnotationPoint) -> Unit,
    onFormFieldResize: (Long, AnnotationRect) -> Unit,
    onPinch: (zoomFactor: Double, live: Boolean) -> Unit,
    onFileDrop: (Int, AnnotationPoint, DragAndDropEvent) -> Boolean,
    modifier: Modifier = Modifier,
    columns: Int = 1,
    /** Extra room above the first page, in px: full screen's [immersiveTopCompensation], so hiding the chrome moves no page. */
    topPaddingPx: Int = 0,
) {
    val listState = rememberLazyListState()
    val rows = remember(state.pageCount, columns) { PageRows(state.pageCount, columns) }
    var preferredPage by remember(state.documentId) { mutableStateOf(state.pageIndex) }
    val horizontalScrollState = rememberScrollState()
    val pinch = remember { PinchState() }
    // The pinch detector outlives recompositions, so it reads these rather than the parameters.
    val laidOutZoom by rememberUpdatedState(state.zoomFactor)
    val currentOnPinch by rememberUpdatedState(onPinch)
    val stampBitmaps = rememberStampBitmaps(state.stampImages)

    BoxWithConstraints(modifier = modifier) {
        val viewportWidthPx = with(LocalDensity.current) { maxWidth.roundToPx() }
        val viewportHeightPx = with(LocalDensity.current) { maxHeight.roundToPx() }
        val slotWidth = (maxWidth - PAGE_GAP * (columns - 1)) / columns
        val slotWidthPx = with(LocalDensity.current) { slotWidth.roundToPx() }
        val pageWidth = slotWidth * state.zoomFactor.toFloat()
        // The gap scales with the pages, so the whole column is the fit-width
        // layout times the zoom: a pinch's scaled picture then matches the
        // relayout exactly, instead of the gap growing as the pages shrink.
        val pageGap = PAGE_GAP * state.zoomFactor.toFloat()
        val rowWidth = pageWidth * columns + pageGap * (columns - 1)
        val pageStepPx = with(LocalDensity.current) { (pageWidth + pageGap).roundToPx() }
        // Laid out past the screen on every side, so a pinch-out's shrunken picture has pages to reveal.
        val overscanX = maxWidth * READER_OVERSCAN
        val overscanY = maxHeight * READER_OVERSCAN

        LaunchedEffect(columns, state.documentId) {
            preferredPage = state.pageIndex
            pinch.clear()
            horizontalScrollState.scrollTo(0)
            if (rows.count > 0) listState.scrollToItem(rows.row(preferredPage))
        }

        LaunchedEffect(listState, slotWidthPx, viewportHeightPx, state.zoomFactor, rows) {
            snapshotFlow { listState.layoutInfo to preferredPage }
                .map { (info, preferred) ->
                    // The list is laid out past the screen (READER_OVERSCAN) and
                    // reports those pages as visible too. Its offsets start at its
                    // content padding, which is the top of the real viewport.
                    val visible = onScreenPages(
                        info.visibleItemsInfo.map { item -> VisiblePage(item.index, item.offset, item.size) },
                        viewportStart = 0,
                        viewportEnd = viewportHeightPx,
                        spacing = info.mainAxisItemSpacing,
                    )
                    // Null exactly when nothing is on screen yet, which is what
                    // makes first()/last() below safe.
                    val current = dominantPage(visible, viewportStart = 0, viewportEnd = viewportHeightPx)
                    current?.let {
                        ReaderPosition(
                            first = rows.first(visible.first().index),
                            last = rows.last(visible.last().index),
                            current = rows.current(it, preferred),
                            viewportWidthPx = slotWidthPx,
                            zoomFactor = state.zoomFactor,
                            viewportHeightPx = viewportHeightPx,
                        )
                    }
                }
                .distinctUntilChanged()
                .collect { position -> if (position != null) onPositionChanged(position) }
        }

        LaunchedEffect(state.scrollTarget) {
            val target = state.scrollTarget ?: return@LaunchedEffect
            preferredPage = target
            listState.animateScrollToItem(rows.row(target))
            if (columns == 2) {
                val offset = pageStepPx * (target % columns)
                horizontalScrollState.animateScrollTo(offset)
            }
            onScrollTargetConsumed()
        }

        val pageWidthPx = with(LocalDensity.current) { pageWidth.roundToPx() }
        LaunchedEffect(state.annotationReveal) {
            val reveal = state.annotationReveal ?: return@LaunchedEffect
            preferredPage = reveal.pageIndex
            val viewport = RevealViewport(pageWidthPx, viewportWidthPx, viewportHeightPx)
            val offset = pageStepPx * (reveal.pageIndex % columns)
            revealAnnotation(reveal, state.pageSizes.getOrNull(reveal.pageIndex), viewport, listState, horizontalScrollState, rows.row(reveal.pageIndex), offset)
            onAnnotationRevealConsumed()
        }

        // Read through state for the same reason as laidOutZoom: the pinch detector outlives this composition.
        val rowWidthPx by rememberUpdatedState(with(LocalDensity.current) { rowWidth.toPx() })
        // A column narrower than the screen is centred, so its content starts this far in.
        val rowLead by rememberUpdatedState(((viewportWidthPx - rowWidthPx) / 2).coerceAtLeast(0f))

        // Where the list stands now, so a step or a release can scroll back under the fingers once its zoom is laid out.
        fun commitPinch(target: Double, live: Boolean, now: Long = 0L) {
            val points = pinch.landingPoints(laidOutZoom)
            if (points == null) {
                // No layout the pinch knows to anchor to: commit the zoom as asked, unanchored.
                if (!live) {
                    pinch.clear()
                    currentOnPinch(target, false)
                }
                return
            }
            val anchor = PinchAnchor(
                fromZoom = laidOutZoom,
                toZoom = target,
                firstItem = listState.firstVisibleItemIndex,
                firstItemOffset = listState.firstVisibleItemScrollOffset,
                scrollX = horizontalScrollState.value,
                leadX = rowLead,
                from = points.first,
                to = points.second,
            )
            if (live) pinch.step(anchor, now) else pinch.land(anchor)
            currentOnPinch(target, live)
        }

        // Keep one horizontal position for the entire page column. Geometry,
        // rather than bitmap scaling, changes with zoom so each page re-renders
        // sharply; a pinch scales the picture only until its zoom is laid out.
        Box(
            modifier = Modifier
                .fillMaxSize()
                .pinchToZoom(
                    enabled = state.pageCount > 0,
                    laidOutZoom = { laidOutZoom },
                    edges = {
                        PinchEdges(
                            left = rowLead - horizontalScrollState.value,
                            width = rowWidthPx,
                            // Only the first page's top is known; further down the list has no fixed edge.
                            top = if (listState.firstVisibleItemIndex == 0) -listState.firstVisibleItemScrollOffset.toFloat() else null,
                        )
                    },
                    pinch = pinch,
                    onStep = { target, now -> commitPinch(target, live = true, now) },
                    onAbandon = { currentOnPinch(laidOutZoom, false) },
                    onRelease = { target -> commitPinch(target, live = false) },
                )
                .landPinch(
                    anchor = { pinch.pending },
                    laidOutZoom = { laidOutZoom },
                    list = listState,
                    horizontal = horizontalScrollState,
                    lead = { rowLead },
                ) { outcome, landedAt ->
                    val deferred = pinch.releaseDeferred
                    when {
                        pinch.settle(outcome == PinchLanding.Land, landedAt) -> pinch.target?.let { commitPinch(it, live = false) }
                        // The step under a lifted pinch can never land: nothing is committed, but renders may resume.
                        deferred -> currentOnPinch(laidOutZoom, false)
                    }
                }
                // Both scrollers are measured larger than the reader and pad
                // their content by as much, so every scroll position, item
                // offset and scroll bound still describes the real viewport;
                // only their clips, and what the list composes, reach further.
                .overscan(horizontal = overscanX, vertical = overscanY)
                .horizontalScroll(horizontalScrollState)
                .padding(horizontal = overscanX),
            contentAlignment = Alignment.TopCenter,
        ) {
            LazyColumn(
                state = listState,
                modifier = Modifier.width(rowWidth).fillMaxHeight(),
                contentPadding = PaddingValues(top = overscanY + with(LocalDensity.current) { topPaddingPx.toDp() }, bottom = overscanY),
                verticalArrangement = Arrangement.spacedBy(pageGap),
            ) {
                items(count = rows.count, key = { index -> rows.first(index) }) { row ->
                    Row(horizontalArrangement = Arrangement.spacedBy(pageGap), verticalAlignment = Alignment.Top) {
                        for (index in rows.first(row)..rows.last(row)) {
                            Box(Modifier.width(pageWidth)) {
                                PageSlot(
                                    pageNumber = index + 1,
                                    page = state.pages[index],
                                    bridge = state.bridgePages[index],
                                    preview = state.previewPages[index],
                                    pinching = pinch.target != null,
                                    size = state.pageSizes.getOrNull(index),
                                    state = state,
                                    stampBitmaps = stampBitmaps,
                                    onAnnotationGesture = onAnnotationGesture,
                                    textSelection = textSelection,
                                    selectionActions = selectionActions,
                                    contentEdit = contentEdit,
                                    onFormFieldTap = onFormFieldTap,
                                    onFormFieldResize = onFormFieldResize,
                                    onFileDrop = onFileDrop,
                                )
                            }
                        }
                        if (rows.last(row) - rows.first(row) + 1 < columns) Spacer(Modifier.width(pageWidth))
                    }
                }
            }
        }
    }
}

@Composable
private fun PageSlot(
    pageNumber: Int,
    page: ImageBitmap?,
    bridge: ImageBitmap?,
    preview: ImageBitmap?,
    pinching: Boolean,
    size: PageSize?,
    state: ViewerState,
    stampBitmaps: Map<Long, ImageBitmap>,
    onAnnotationGesture: (Int, AnnotationPoint, AnnotationPoint, List<AnnotationPoint>, Double) -> Unit,
    textSelection: TextSelectionGestures,
    selectionActions: SelectionActions,
    contentEdit: ContentEditActions,
    onFormFieldTap: (Int, AnnotationPoint) -> Unit,
    onFormFieldResize: (Long, AnnotationRect) -> Unit,
    onFileDrop: (Int, AnnotationPoint, DragAndDropEvent) -> Boolean,
) {
    val haptics = LocalHapticFeedback.current
    var origin by remember { mutableStateOf<AnnotationPoint?>(null) }
    var current by remember { mutableStateOf<AnnotationPoint?>(null) }
    var stroke by remember { mutableStateOf(emptyList<AnnotationPoint>()) }
    var pageWidthPx by remember { mutableStateOf(0) }
    var pageCoordinates by remember { mutableStateOf<LayoutCoordinates?>(null) }
    var moveDrag by remember { mutableStateOf<MoveDrag?>(null) }
    // A marquee being dragged, and a multi-selection being carried, on this page (B25 T-208).
    var marqueeDrag by remember { mutableStateOf<PageDrag?>(null) }
    var selectionDrag by remember { mutableStateOf<PageDrag?>(null) }
    // A picked image or shape, or a field armed for a move, being dragged by its body or a corner.
    var boxDrag by remember { mutableStateOf<BoxDrag?>(null) }
    // A long-press or handle drag is under way: the selection toolbar hides until the finger lifts.
    var selecting by remember { mutableStateOf(false) }
    var toolbarSize by remember { mutableStateOf(IntSize.Zero) }
        val density = LocalDensity.current.density.toDouble()
        val pageIndex = pageNumber - 1
        // Edit content claims every tap on the page, and nothing else: no drag-select, no annotation drag —
        // except dragging the box of an armed move on this page.
        val contentMode = state.contentEdit != null
        val movingHere = state.contentEdit?.moving?.takeIf { it.pageIndex == pageIndex }
        // So does a field placement or move the Form fields panel armed.
        val formMode = state.formFields?.armed != null
        val tapMode = contentMode || formMode
        // Long-press then drag gathers a marquee, and a long-press alone one item — while nothing is open or armed.
        val gathering = contentMode && state.contentEdit?.idle == true
        val multiHere = state.contentEdit?.selection?.takeIf { it.pageIndex == pageIndex }
        // The image or shape a tap picked in Edit content, and the field the Form fields panel armed for a move:
        // either shows handles to drag here.
        val pickedHere = state.contentEdit?.picked?.takeIf { it.pageIndex == pageIndex }
        val fieldMoveHere = (state.formFields?.armed as? FormFieldTap.Move)
            ?.let { armed -> state.formFields.fields.firstOrNull { it.id == armed.fieldId && it.pageIndex == pageIndex } }
        val handleBox = pickedHere?.bounds ?: fieldMoveHere?.rect
        // While the panel fills, with nothing armed, the fields a tap reaches are outlined.
        val fillableHere = state.formFields?.takeIf { it.armed == null && !contentMode }?.fields?.filter { it.pageIndex == pageIndex }.orEmpty()
        // Selecting text — long-press, double tap, handles, the toolbar — belongs to the plain reader, as the long-press always did.
        val selectionTools = state.activeAnnotationTool == AnnotationTool.Pointer && !tapMode
        LaunchedEffect(pageIndex, contentMode) { if (contentMode) contentEdit.onPageShown(pageIndex) }
        // Nothing sharp, no bridge, no preview: while a pinch is showing, a
        // blank page — a spinner on every uncovered page reads as the whole
        // reader loading. Otherwise the spinner, for a page genuinely loading.
        val nothingToShow = page == null && bridge == null && preview == null
        Box(
        modifier = Modifier
            .fillMaxWidth()
            .aspectRatio(size.aspectRatio())
            .clip(RoundedCornerShape(2.dp))
            .background(if (nothingToShow && pinching) BLANK_PAGE_COLOR else MaterialTheme.colorScheme.surfaceVariant),
        contentAlignment = Alignment.Center,
    ) {
        // The base layer: low resolution, filling the slot until something sharper covers it.
        if (preview != null && page == null) {
            Image(
                bitmap = preview,
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.FillBounds,
            )
        }
        if (bridge != null) {
            Image(
                bitmap = bridge,
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.Fit,
            )
        }
        if (page != null) {
            Image(
                bitmap = page,
                contentDescription = stringResource(R.string.reader_page_item, pageNumber),
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.Fit,
            )
        }
        if (nothingToShow && !pinching) {
            CircularProgressIndicator(modifier = Modifier.size(24.dp))
        }
        if (size != null) {
            val scale = maxOf(1, pageWidthPx).toDouble() / size.widthPt
            // Taps and overlays both go through the page's turn: on a rotated page a bare y-flip misplaces every one.
            val placement = PagePlacement(size, scale)
            fun point(offset: Offset) = placement.pointToPdf(offset.x.toDouble(), offset.y.toDouble())
            val knobRadiusPx = SELECTION_KNOB_RADIUS_DP * density
            val textSelectionHere = state.textSelection?.takeIf { it.pageIndex == pageIndex && selectionTools }
            val handleSpots = textSelectionHere?.let { selectionHandleSpots(it, placement, knobRadiusPx) }.orEmpty()
            // The handle detector outlives recompositions — every step of its own drag republishes the selection.
            val currentHandleSpots by rememberUpdatedState(handleSpots)
            androidx.compose.foundation.Canvas(
                modifier = Modifier
                    .fillMaxSize()
                    .onSizeChanged { pageWidthPx = it.width }
                    .onGloballyPositioned { pageCoordinates = it }
                    // A file dropped on this page: an image stamps at the drop point, through the same turn as a tap.
                    .fileDropTarget { event ->
                        val coordinates = pageCoordinates ?: return@fileDropTarget false
                        val at = dropPosition(event, coordinates)
                        onFileDrop(pageIndex, point(at), event)
                    }
                    .pointerInput(pageNumber, placement, state.activeAnnotationTool, state.selectedAnnotationId, contentMode, formMode, gathering) {
                        detectTapGestures(
                            // In pointer mode a long-press belongs to text
                            // selection below. Declaring it here is what stops
                            // the finger lifting from also counting as a tap,
                            // which would clear the selection it just made.
                            onLongPress = if (selectionTools || gathering) ({ }) else null,
                            // A double tap selects the word under it, as a long-press that never moves does.
                            onDoubleTap = if (selectionTools) ({ offset ->
                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                textSelection.onWord(pageIndex, point(offset))
                            }) else null,
                        ) { offset ->
                            val tap = point(offset)
                            val reach = handleReachPoints(HANDLE_REACH_DP, density, scale)
                            when {
                                formMode -> onFormFieldTap(pageIndex, tap)
                                contentMode -> contentEdit.onTap(pageIndex, tap, reach)
                                else -> onAnnotationGesture(pageIndex, tap, tap, emptyList(), reach)
                            }
                        }
                    }
                    .pointerInput(pageNumber, placement, movingHere) {
                        // An armed move: grabbing the run's or image's box drags it, its pixels following
                        // the finger, and lifting places it — the same edit a tap at the new corner sends.
                        // A drag anywhere else stays the list's scroll.
                        val target = movingHere ?: return@pointerInput
                        val reach = handleReachPoints(HANDLE_REACH_DP, density, scale)
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false)
                            val from = point(down.position)
                            if (!grabs(target.bounds, from, reach)) return@awaitEachGesture
                            val slopChange = awaitTouchSlopOrCancellation(down.id) { change, _ -> change.consume() } ?: return@awaitEachGesture
                            moveDrag = MoveDrag(from, point(slopChange.position))
                            val completed = drag(slopChange.id) { change ->
                                change.consume()
                                moveDrag = MoveDrag(from, point(change.position))
                            }
                            val end = moveDrag?.to
                            moveDrag = null
                            if (completed && end != null) contentEdit.onTap(pageIndex, draggedCorner(target.bounds, from, end), reach)
                        }
                    }
                    .marqueeGesture(
                        gathering, placement, haptics, onPreview = { marqueeDrag = it },
                        onSelect = { area -> contentEdit.onMarquee(pageIndex, area) },
                        onPress = { at -> contentEdit.onPress(pageIndex, at, handleReachPoints(HANDLE_REACH_DP, density, scale)) },
                    )
                    // After the marquee, so it sees the touch first: a drag that starts in the selection carries it.
                    .dragSelection(
                        multiHere, placement, handleReachPoints(HANDLE_REACH_DP, density, scale), onPreview = { selectionDrag = it },
                        onDrop = { dx, dy -> contentEdit.onMoveSelection(pageIndex, dx, dy) },
                    )
                    // After the selection drag, so it sees the touch first: the picked item's or armed field's handles.
                    .dragHandles(
                        handleBox, placement, handleReachPoints(HANDLE_REACH_DP, density, scale), key = pickedHere ?: fieldMoveHere,
                        // A page-size scan keeps only its corners: a drag on its body scrolls the list.
                        bodyDrag = pickedHere == null || bodyDragAllowed(pickedHere.bounds, size),
                        onPreview = { boxDrag = it },
                        onDrop = { drag ->
                            when {
                                pickedHere != null -> contentEdit.onDragPicked(pageIndex, drag.mode, drag.from, drag.to)
                                fieldMoveHere != null -> {
                                    val to = boxDraggedRect(fieldMoveHere.rect, drag.mode, drag.from, drag.to, size)
                                    // A body drag is the move a tap at the new top-left corner sends; a corner drag a resize.
                                    if (drag.mode == DragMode.Move) onFormFieldTap(pageIndex, AnnotationPoint(to.x, to.y + to.height))
                                    else onFormFieldResize(fieldMoveHere.id, to)
                                }
                            }
                        },
                    )
                    .pointerInput(pageNumber, placement, state.activeAnnotationTool, tapMode) {
                        // Long-press, then drag: the Android text-selection
                        // gesture. A plain drag stays the list's scroll — it
                        // moves past touch slop before the long-press fires,
                        // which cancels this detector.
                        if (state.activeAnnotationTool != AnnotationTool.Pointer || tapMode) return@pointerInput
                        detectDragGesturesAfterLongPress(
                            onDragStart = { offset ->
                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                selecting = true
                                textSelection.onStart(pageIndex, point(offset))
                            },
                            onDrag = { change, _ ->
                                change.consume()
                                textSelection.onMove(point(change.position))
                            },
                            onDragEnd = { selecting = false; textSelection.onEnd() },
                            onDragCancel = { selecting = false; textSelection.onEnd() },
                        )
                    }
                    .pointerInput(pageNumber, placement, state.activeAnnotationTool, state.selectedAnnotationId, tapMode) {
                        if (tapMode) return@pointerInput
                        val reach = handleReachPoints(HANDLE_REACH_DP, density, scale)
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false)
                            val downPoint = point(down.position)
                            val selected = state.annotations.firstOrNull { it.id == state.selectedAnnotationId && it.pageIndex == pageIndex }
                            // A drawing tool always claims the gesture; the pointer
                            // tool only claims it on a hit against the selected
                            // annotation's body or a resize handle. Anything else
                            // in pointer mode is left unconsumed so the enclosing
                            // LazyColumn can still claim it as a scroll.
                            val claimsGesture = state.activeAnnotationTool != AnnotationTool.Pointer ||
                                (selected != null && dragModeAt(selected, downPoint, reach) != null)
                            if (!claimsGesture) return@awaitEachGesture

                            val slopChange = awaitTouchSlopOrCancellation(down.id) { change, _ -> change.consume() }
                            if (slopChange != null) {
                                // From where the finger went down, not where it passed the slop: the item keeps up with it.
                                origin = downPoint
                                current = point(slopChange.position)
                                stroke = listOf(downPoint, requireNotNull(current))
                                // Cleared even when the gesture is cut short: putting the tool down mid-drag
                                // restarts this block, and a preview left behind would be drawn as a ghost
                                // the next time a tool is armed.
                                try {
                                    val completed = drag(slopChange.id) { change ->
                                        change.consume()
                                        current = point(change.position)
                                        if (state.activeAnnotationTool == AnnotationTool.Ink) stroke = stroke + requireNotNull(current)
                                    }
                                    val start = origin
                                    val end = current
                                    if (completed && start != null && end != null) onAnnotationGesture(pageIndex, start, end, stroke, reach)
                                } finally {
                                    origin = null; current = null; stroke = emptyList()
                                }
                            }
                        }
                    }
                    .pointerInput(pageNumber, placement, selectionTools) {
                        // Grabbing a knob of this page's selection drags that end. Declared last so it sees the
                        // touch first: consuming the down keeps it from the tap (which would clear the selection),
                        // the long-press and the list's scroll. A touch anywhere else is left alone.
                        if (!selectionTools) return@pointerInput
                        val reachPx = SELECTION_KNOB_REACH_DP.dp.toPx().toDouble()
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false)
                            val spots = currentHandleSpots
                            val handle = handleAt(spots, down.position.x.toDouble(), down.position.y.toDouble(), reachPx) ?: return@awaitEachGesture
                            val spot = spots.first { it.handle == handle }
                            down.consume()
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            // The finger holds the knob, below the text: carry its offset from the line edge, so the
                            // caret tracks the line the knob hangs from rather than whatever is under the fingertip.
                            val edge = placement.placePoint(spot.caretPoint)
                            val grab = Offset((down.position.x - edge.x).toFloat(), (down.position.y - edge.y).toFloat())
                            selecting = true
                            textSelection.onGrab(handle, spot.caretPoint)
                            drag(down.id) { change ->
                                change.consume()
                                textSelection.onMove(point(change.position - grab))
                            }
                            selecting = false
                            textSelection.onEnd()
                        }
                    },
            ) {
                // While an armed move is dragged, where its box would land now.
                val dragged = movingHere?.let { target -> moveDrag?.let { drag -> movedRect(target.bounds, draggedCorner(target.bounds, drag.from, drag.to)) } }
                // Only the renderer paints the words or the picture, so the drag lifts them off the page's own bitmap.
                // A path is lifted by its padded box, the one it is outlined and hit in: a hairline rule has no height of its own.
                if (movingHere != null && dragged != null) (page ?: bridge)?.let { bitmap ->
                    val landing = if (movingHere is ContentTarget.Path) dragged.padded(PATH_PAD) else dragged
                    drawLifted(bitmap, placement.placeRect(movingHere.drawnBounds), placement.placeRect(landing))
                }
                // Paths first, under the images, so a caption's outline sits on top of the frame it is printed in.
                state.contentEdit?.paths?.get(pageIndex)?.let { drawPathOutlines(it, state.contentEdit.movingPath, dragged, placement) }
                // Images next, so a caption's outline sits on top of the photo it is printed over.
                // The run or image an armed move will place is drawn heavier, so the reader sees what the next tap moves.
                state.contentEdit?.images?.get(pageIndex)?.forEach { image ->
                    val moving = state.contentEdit.movingImage?.id == image.id
                    val bounds = if (moving && dragged != null) dragged else image.bounds
                    val placed = placement.placeRect(bounds)
                    drawRect(
                        if (moving) Color(0xFF20A060) else Color(0x9920A060),
                        placed.topLeft,
                        placed.size,
                        style = Stroke(if (moving) 5f else 2f),
                    )
                }
                state.contentEdit?.blocks?.get(pageIndex)?.let { drawTextOutlines(it, state.contentEdit.movingBlock, dragged, placement) }
                drawFillableFields(fillableHere, state.formFields?.focusedFieldId, placement)
                // The picked item or armed field: lifted off the page under the finger while dragged — scaled
                // for a corner — and outlined with a knob on each corner where it is, or where it would land.
                if (handleBox != null) {
                    val landing = boxDrag?.let { drag -> boxDraggedRect(handleBox, drag.mode, drag.from, drag.to, size) }
                    if (landing != null) (page ?: bridge)?.let { bitmap ->
                        val pad = if (pickedHere is ContentTarget.Path) PATH_PAD else 0.0
                        drawLifted(bitmap, placement.placeRect(handleBox.padded(pad)), placement.placeRect(landing.padded(pad)))
                    }
                    drawBoxHandles(landing ?: handleBox, placement)
                }
                drawSelection(multiHere, selectionDrag, marqueeDrag, page ?: bridge, placement)
                state.textSelection?.takeIf { it.pageIndex == pageIndex }?.rects?.forEach { rect ->
                    val placed = placement.placeRect(rect)
                    drawRect(SELECTION_COLOR.copy(alpha = .33f), placed.topLeft, placed.size)
                }
                drawSelectionHandles(handleSpots)
                // Current search match only, mirroring the Linux/Windows shells:
                // one hit highlighted at a time, cleared as soon as the user
                // steps to another match or page.
                state.searchHits.getOrNull(state.searchIndex)?.takeIf { it.pageIndex == pageIndex }?.characterBounds?.forEach { rect ->
                    val placed = placement.placeRect(rect)
                    drawRect(Color(0x60FFD60A), placed.topLeft, placed.size)
                    drawRect(Color(0xFFFF8C00), placed.topLeft, placed.size, style = Stroke(1f))
                }
                val previewOrigin = origin
                val previewCurrent = current
                val selectedAnnotation = state.annotations.firstOrNull { it.id == state.selectedAnnotationId && it.pageIndex == pageIndex }
                // Live preview of an in-progress move/resize on the selected
                // annotation: without this, dragging it showed no feedback
                // until release actually applied the edit.
                val draggedAnnotation = if (state.activeAnnotationTool == AnnotationTool.Pointer && selectedAnnotation != null && previewOrigin != null && previewCurrent != null) {
                    when (val mode = dragModeAt(selectedAnnotation, previewOrigin, handleReachPoints(HANDLE_REACH_DP, density, scale))) {
                        DragMode.Move -> selectedAnnotation.translated(previewCurrent.x - previewOrigin.x, previewCurrent.y - previewOrigin.y)
                        is DragMode.Resize -> annotationResizedRect(selectedAnnotation, mode.corner, previewCurrent)?.let { rect -> selectedAnnotation.copy(rect = rect) }
                        null -> null
                    }
                } else null
                state.annotations.filter { it.pageIndex == pageIndex }.forEach { annotation ->
                    val shown = if (annotation.id == draggedAnnotation?.id) draggedAnnotation else annotation
                    drawAnnotationShape(shown, placement, selected = annotation.id == state.selectedAnnotationId, stampBitmaps[annotation.id])
                }
                // Live preview of the annotation being placed: without this, a
                // highlight/underline/strikeout/ink stroke was invisible until
                // the finger lifted and onAnnotationGesture actually applied it.
                if (state.activeAnnotationTool != AnnotationTool.Pointer && previewOrigin != null && previewCurrent != null) {
                    drawAnnotationShape(placementAnnotation(state.activeAnnotationTool, pageIndex, previewOrigin, previewCurrent, stroke), placement, selected = false)
                }
            }
            // The bar over the selection, once the finger has let go of it. Measured on its first frame,
            // so that frame places it as if it had no size; the next one has the real one.
            if (textSelectionHere != null && !selecting) {
                val origin = selectionToolbarOrigin(
                    handleSpots,
                    toolbarSize.width.toDouble(),
                    toolbarSize.height.toDouble(),
                    pageWidthPx.toDouble(),
                    size.heightPt * scale,
                    gapPx = 8 * density,
                    knobRadiusPx = knobRadiusPx,
                )
                if (origin != null) {
                    SelectionToolbar(
                        selectionActions,
                        canMarkup = state.annotationEditingAllowed,
                        modifier = Modifier
                            .align(Alignment.TopStart)
                            .offset { IntOffset(origin.x.roundToInt(), origin.y.roundToInt()) }
                            .onSizeChanged { toolbarSize = it },
                    )
                }
            }
        }
    }
}

/** An armed move's drag, from where the finger grabbed the box to where it is now, in PDF points. */
private class MoveDrag(val from: AnnotationPoint, val to: AnnotationPoint)

/**
 * Copies the part of [bitmap] under [from] — the page as drawn, so a run's own
 * glyphs or an image's own pixels — to [to], stretched when [to] is another
 * size: a corner being dragged. Clipped to the page: a box that hangs off it
 * has no pixels there to lift.
 */
internal fun androidx.compose.ui.graphics.drawscope.DrawScope.drawLifted(bitmap: ImageBitmap, from: PlacedRect, to: PlacedRect) {
    val left = from.left.coerceAtLeast(0.0)
    val top = from.top.coerceAtLeast(0.0)
    val right = (from.left + from.width).coerceAtMost(size.width.toDouble())
    val bottom = (from.top + from.height).coerceAtMost(size.height.toDouble())
    if (right <= left || bottom <= top) return
    val sx = bitmap.width / size.width.toDouble()
    val sy = bitmap.height / size.height.toDouble()
    val kx = if (from.width > 0.0) to.width / from.width else 1.0
    val ky = if (from.height > 0.0) to.height / from.height else 1.0
    val srcX = (left * sx).roundToInt().coerceIn(0, bitmap.width - 1)
    val srcY = (top * sy).roundToInt().coerceIn(0, bitmap.height - 1)
    val srcSize = IntSize(
        ((right - left) * sx).roundToInt().coerceIn(1, bitmap.width - srcX),
        ((bottom - top) * sy).roundToInt().coerceIn(1, bitmap.height - srcY),
    )
    drawImage(
        bitmap,
        srcOffset = IntOffset(srcX, srcY),
        srcSize = srcSize,
        dstOffset = IntOffset((to.left + (left - from.left) * kx).roundToInt(), (to.top + (top - from.top) * ky).roundToInt()),
        dstSize = IntSize(((right - left) * kx).roundToInt().coerceAtLeast(1), ((bottom - top) * ky).roundToInt().coerceAtLeast(1)),
        alpha = 0.85f,
    )
}


private val PlacedRect.topLeft get() = Offset(left.toFloat(), top.toFloat())
private val PlacedRect.size get() = androidx.compose.ui.geometry.Size(width.toFloat(), height.toFloat())
private fun PagePlacement.offset(x: Double, y: Double) = placePoint(AnnotationPoint(x, y)).let { Offset(it.x.toFloat(), it.y.toFloat()) }

/**
 * Draws [annotation] where [placement] puts it. Rules and handles are placed as
 * page-space points, not as edges of the placed rect: on a turned page the
 * rect's PDF bottom edge — where an underline sits — is no longer at the bottom.
 */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.drawAnnotationShape(
    annotation: dev.vitela.pdf.core.Annotation,
    placement: PagePlacement,
    selected: Boolean,
    stamp: ImageBitmap? = null,
) {
    val color = annotation.color?.let { Color(it.red, it.green, it.blue) } ?: Color(0xFF3366CC)
    annotation.rect?.let { rect ->
        val placed = placement.placeRect(rect)
        val right = rect.x + rect.width
        val top = rect.y + rect.height
        when (annotation.kind) {
            dev.vitela.pdf.core.AnnotationKind.Highlight -> drawRect(color.copy(alpha = if (selected) .65f else .4f), placed.topLeft, placed.size)
            dev.vitela.pdf.core.AnnotationKind.Underline -> drawLine(color, placement.offset(rect.x, rect.y), placement.offset(right, rect.y), 2f)
            dev.vitela.pdf.core.AnnotationKind.Strikeout -> drawLine(color, placement.offset(rect.x, rect.y + rect.height / 2), placement.offset(right, rect.y + rect.height / 2), 2f)
            dev.vitela.pdf.core.AnnotationKind.Stamp -> {
                stamp?.let { drawStampImage(it, rect, placement) }
                // The picture alone is the stamp; the outline only marks it while selected or still undecoded.
                if (stamp == null || selected) drawRect(color, placed.topLeft, placed.size, style = Stroke(if (selected) 3f else 2f))
            }
            dev.vitela.pdf.core.AnnotationKind.FreeText -> {
                // The box has no border in the saved file: its text is drawn from the core's lines,
                // and an outline only marks it while selected, so there is something to grab.
                freeTextDrawing(annotation, placement)?.let { drawFreeText(it) }
                if (selected) drawRect(color, placed.topLeft, placed.size, style = Stroke(3f))
            }
            else -> drawRect(color, placed.topLeft, placed.size, style = Stroke(if (selected) 3f else 2f))
        }
        if (selected && annotation.supportsResize) {
            // Round knobs sized in dp, the same as a picked image's, so a corner is
            // easy to see and to grab on any screen.
            drawCornerKnobs(rect, placement)
        }
    }
    if (annotation.kind == dev.vitela.pdf.core.AnnotationKind.Ink && annotation.points.size > 1) annotation.points.zipWithNext().forEach { (a, b) -> drawLine(color, placement.offset(a.x, a.y), placement.offset(b.x, b.y), if (selected) 3f else 2f) }
}

/** The reader's text-selection callbacks — long-press drag, handle drag, double tap — in PDF-space points. */
internal class TextSelectionGestures(
    val onStart: (pageIndex: Int, point: AnnotationPoint) -> Unit,
    val onMove: (AnnotationPoint) -> Unit,
    val onEnd: () -> Unit,
    /** A finger grabbed a handle; the drag then reports through [onMove] and [onEnd] like a long-press. */
    val onGrab: (SelectionHandle, AnnotationPoint) -> Unit,
    /** A double tap: the word under the point. */
    val onWord: (pageIndex: Int, point: AnnotationPoint) -> Unit,
)
