package dev.vitela.pdf.viewer

import dev.vitela.pdf.core.PdfCoreResult
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The reader: what to rasterize, keep, and evict as the user scrolls and zooms. */
internal class ViewerReader(private val session: ViewerSession) {
    private val state = session.state

    /**
     * Pages with a render in flight, mapped to the [layoutGeneration] they
     * were started for, so a scroll tick never queues the same page twice and
     * a render left over from the previous layout cannot evict the entry
     * belonging to its replacement.
     */
    private val inFlight = mutableMapOf<Int, Int>()

    /**
     * The window a finished render is still wanted for. A render that lands
     * after the user scrolled past its page must be dropped, not cached —
     * otherwise fast scrolling grows the resident set past [CACHE_PAGES].
     */
    private var cacheWindow: IntRange = IntRange.EMPTY

    /** Slot width every cached bitmap was rasterized for. Zero until the reader is laid out. */
    private var renderWidthPx = 0
    private var renderZoomFactor = DEFAULT_ZOOM_FACTOR

    /**
     * Bumped whenever [renderWidthPx] changes. Fit-to-width ties a bitmap to
     * the width it was rendered for, so a rotation invalidates the whole cache
     * *and* every render already in flight; the generation is how a finished
     * render knows it is answering a question nobody is asking any more.
     */
    private var layoutGeneration = 0

    /** The last position the list reported, so a layout change can drive the same window again. */
    private var lastPosition: ReaderPosition? = null

    /**
     * The top page and page count the status last reported. Over an action's
     * hint, a position with the same top page and count — a chip row or the
     * chrome resizing the viewport drops or adds pages only at the bottom, a
     * zoom re-drive — leaves the hint; a page status keeps following.
     */
    private var reportedTop: Pair<Int, Int>? = null

    /**
     * A pinch-out is relaying the list out under fingers still on the glass.
     * Each of its steps is a new zoom, so rasterizing for one would be thrown
     * away by the next: until the fingers lift only a page with nothing at all
     * to show is rendered. See [wantsRender].
     */
    private var pinching = false

    /**
     * Sharp renders still running on the core, stale ones included: they
     * occupy it all the same, and previews wait until none is.
     */
    private var sharpRunning = 0

    private val previews = ReaderPreviews(session) { sharpRunning > 0 }

    /** A new document replaced the old one: nothing in flight or cached is wanted any more. */
    fun reset() {
        inFlight.clear()
        cacheWindow = IntRange.EMPTY
        lastPosition = null
        reportedTop = null
        pinching = false
        previews.reset()
    }

    /**
     * Makes every render in flight answer a question nobody is asking, without
     * touching what is on screen yet. For the moment before the document swaps
     * the preview those renders read; [layoutChanged] follows once it has.
     */
    fun retireRenders() {
        layoutGeneration += 1
        inFlight.clear()
        previews.retire()
    }

    /**
     * The pages themselves changed (moved, turned or removed), so every cached
     * bitmap and every render in flight shows a page that is no longer there.
     * Unlike a zoom there is no bridge to keep: an old picture under a new page
     * would be the wrong page. [redrive] asks the window the list last reported
     * to render again; it is off while the grid hides the list, which drives the
     * window itself when it returns.
     */
    fun layoutChanged(redrive: Boolean) {
        layoutGeneration += 1
        inFlight.clear()
        state.value = state.value.copy(pages = emptyMap(), bridgePages = emptyMap())
        previews.invalidate()
        val position = lastPosition ?: return
        val last = (state.value.pageCount - 1).coerceAtLeast(0)
        if (redrive && state.value.pageCount > 0) {
            onPositionChanged(
                position.copy(
                    first = position.first.coerceAtMost(last),
                    last = position.last.coerceAtMost(last),
                    current = position.current.coerceAtMost(last),
                ),
            )
        }
    }

    /**
     * The pages stayed where they were but look different — a filled field —
     * so every bitmap is stale. Unlike [layoutChanged] each keeps standing in
     * as a bridge until its redraw lands: the old picture is still the right
     * page, just not its newest value. [redrive] is as for [layoutChanged].
     */
    fun pagesRedrawn(redrive: Boolean) {
        layoutGeneration += 1
        inFlight.clear()
        state.value = state.value.withInvalidatedPageBitmaps(cacheWindow)
        previews.invalidate()
        if (redrive) lastPosition?.let(::onPositionChanged)
    }

    /**
     * Drives the first window of a just-opened document rather than waiting
     * for the reader: opening a second document while the list is already
     * parked at page 0 reports an unchanged position, which the reader's
     * distinctUntilChanged would swallow.
     */
    fun showFirstWindow(pageCount: Int) {
        if (pageCount > 0) {
            onPositionChanged(ReaderPosition(0, 0, 0, renderWidthPx, state.value.zoomFactor))
        }
    }

    /** Whether page [pageIndex] is in the reader's view, at least in part; true before the reader has reported one, so nothing scrolls on a guess. */
    fun isOnScreen(pageIndex: Int): Boolean = lastPosition?.let { pageIndex in it.first..it.last } ?: true

    /**
     * Called by the reader whenever what is on screen changes. This is the
     * single driver of rendering: it decides what to rasterize, what to keep,
     * and what to evict, exactly like the GTK shell's viewport tick.
     */
    fun onPositionChanged(position: ReaderPosition) {
        if (session.document == null) return
        val pageCount = state.value.pageCount
        if (pageCount == 0) return
        // Effects from the old composition may report once while a zoom
        // recomposes. They must not restore its retired render parameters.
        if (position.zoomFactor != state.value.zoomFactor) return
        lastPosition = position
        if (position.viewportWidthPx > 0 && (position.viewportWidthPx != renderWidthPx || position.zoomFactor != renderZoomFactor)) {
            // A rotation, resize, or zoom creates a new bitmap generation. The
            // old cache remains only as a temporary, cache-window-bound bridge.
            renderWidthPx = position.viewportWidthPx
            renderZoomFactor = position.zoomFactor
            layoutGeneration += 1
            inFlight.clear()
            state.value = state.value.withInvalidatedPageBitmaps(cacheWindow)
        }
        cacheWindow = pageWindow(position.first, position.last, pageCount, CACHE_PAGES)
        val top = position.first to pageCount
        val current = state.value.status
        val status = if (top != reportedTop || isPageStatus(current)) visibleRangeStatus(position.first, position.last, pageCount) else current
        reportedTop = top
        state.value = state.value.copy(
            pageIndex = boundedPageIndex(position.current, pageCount),
            status = status,
        ).withRetainedPageBitmaps(cacheWindow)
        // Nothing has been measured yet, so there is no width to fit to.
        // The reader's first layout pass calls back with a real one.
        if (renderWidthPx <= 0) return
        for (pageIndex in renderOrder(position.first, position.last, pageCount)) {
            val standIn = pageIndex in state.value.bridgePages || pageIndex in state.value.previewPages
            if (wantsRender(pinching, pageIndex in state.value.pages, standIn)) renderPage(pageIndex)
        }
        // After the sharp renders were queued, so none waits behind a preview.
        previews.onPositionChanged(position.first, position.last, boundedPageIndex(position.current, pageCount), pageCount)
    }

    /** Consumed by the reader once it has scrolled, so the target fires once. */
    fun consumeScrollTarget() {
        if (state.value.scrollTarget != null) state.value = state.value.copy(scrollTarget = null)
    }

    /** Previous/Next page: the same guard as [goTo], so the grid never leaves a target behind. */
    fun navigate(delta: Int) {
        if (!pageNavigationEnabled(state.value)) return
        scrollTo(state.value.pageIndex + delta)
    }

    /** Picked from the page list: a scroll only, never an edit. */
    fun goTo(pageIndex: Int) {
        if (!pageNavigationEnabled(state.value)) return
        scrollTo(pageIndex)
    }

    private fun scrollTo(pageIndex: Int) {
        state.value = state.value.copy(scrollTarget = boundedPageIndex(pageIndex, state.value.pageCount))
    }

    fun zoomIn() {
        changeZoom(zoomIn(state.value.zoomFactor))
    }

    fun zoomOut() {
        changeZoom(zoomOut(state.value.zoomFactor))
    }

    /**
     * A pinch lands wherever the fingers stopped, not on a rung; [live] while
     * they are still down. Lifting on the zoom the last step already laid out
     * changes nothing the list would report, so the lift itself drives the
     * window to render sharp.
     */
    fun setZoom(zoomFactor: Double, live: Boolean = false) {
        pinching = live
        if (!changeZoom(clampZoomFactor(zoomFactor)) && !live) lastPosition?.let(::onPositionChanged)
    }

    fun fitWidth() {
        changeZoom(DEFAULT_ZOOM_FACTOR)
    }

    /**
     * Shows the current page whole. The list keeps its pixel offset across a
     * zoom, which would leave the page part-scrolled, so it also scrolls to the
     * page's top.
     */
    fun fitPage() {
        val position = lastPosition ?: return
        val pageIndex = state.value.pageIndex
        val zoomFactor = fitPageZoomFactor(state.value.pageSizes.getOrNull(pageIndex), position.viewportWidthPx, position.viewportHeightPx) ?: return
        changeZoom(zoomFactor)
        scrollTo(pageIndex)
    }

    /** False when there was nothing to change. */
    private fun changeZoom(zoomFactor: Double): Boolean {
        if (session.document == null || zoomFactor == state.value.zoomFactor) return false
        // Page geometry changes immediately. Keep cache-window pages beneath the
        // next generation until their sharp replacements arrive.
        layoutGeneration += 1
        inFlight.clear()
        renderWidthPx = 0
        state.value = state.value.copy(zoomFactor = zoomFactor).withInvalidatedPageBitmaps(cacheWindow)
        return true
    }

    private fun renderPage(pageIndex: Int) {
        val openDocument = session.document ?: return
        val generation = layoutGeneration
        if (inFlight[pageIndex] == generation) return
        inFlight[pageIndex] = generation
        val dpi = renderDpi(state.value.pageSizes.getOrNull(pageIndex), renderWidthPx, renderZoomFactor)
        sharpRunning += 1
        session.scope.launch {
            // The per-pixel conversion (up to MAX_PAGE_PIXELS) runs off the
            // main thread too: the main thread only swaps the finished bitmap in.
            val result = try {
                withContext(session.compute) { openDocument.renderPage(pageIndex, dpi).toPageBitmap() }
            } finally {
                sharpRunning -= 1
            }
            // Idle again: the previews may take their turn.
            previews.pump()
            if (inFlight[pageIndex] == generation) inFlight.remove(pageIndex)
            // A render outlives the document that started it when the user
            // opens another file mid-scroll, and outlives its own layout when
            // the device rotates. Either way the bitmap belongs to nobody.
            // Checked here, on the main thread that owns the generation, so a
            // conversion that finished late is dropped like a late render.
            if (session.document !== openDocument || !acceptsRenderCompletion(generation, layoutGeneration, pageIndex, cacheWindow)) return@launch
            when (result) {
                is PdfCoreResult.Success -> {
                    val bitmap = result.value ?: return@launch
                    state.value = state.value.withReplacementPage(pageIndex, bitmap)
                }
                is PdfCoreResult.Failure -> state.value = state.value.copy(status = userMessage(result.error))
            }
        }
    }
}

private fun ViewerState.withInvalidatedPageBitmaps(window: IntRange): ViewerState {
    val bitmaps = invalidatePageBitmaps(PageBitmaps(pages, bridgePages), window)
    return copy(pages = bitmaps.pages, bridgePages = bitmaps.bridges)
}

private fun ViewerState.withRetainedPageBitmaps(window: IntRange): ViewerState {
    val bitmaps = retainPageBitmaps(PageBitmaps(pages, bridgePages), window)
    return copy(pages = bitmaps.pages, bridgePages = bitmaps.bridges)
}

private fun ViewerState.withReplacementPage(pageIndex: Int, page: androidx.compose.ui.graphics.ImageBitmap): ViewerState {
    val bitmaps = replacePageBitmap(PageBitmaps(pages, bridgePages), pageIndex, page)
    return copy(pages = bitmaps.pages, bridgePages = bitmaps.bridges)
}
