package dev.vitela.pdf.viewer

import dev.vitela.pdf.R
import dev.vitela.pdf.core.AnnotationPoint
import dev.vitela.pdf.core.AnnotationRect
import dev.vitela.pdf.core.ContentImage
import dev.vitela.pdf.core.ContentPath
import dev.vitela.pdf.core.ContentSelection
import dev.vitela.pdf.core.ContentTextBlock
import dev.vitela.pdf.text.UiText
import kotlin.math.max

/**
 * Edit content mode: a tap on a line of text the page itself paints opens the
 * whole line — a block of runs — for retyping, moving or deleting, a tap on an image it paints opens it for
 * resizing, moving, replacing or deleting, a tap on a vector path — a table
 * border, a rule, a shaded box — opens it for resizing, moving or deleting, and
 * Add text, Add image or Paste content claims the next tap for something new. [blocks],
 * [images] and [paths] hold each page's content as last read — only pages that were shown or tapped — so the outlines
 * describe what the page now shows. A long-press, or a long-press and drag, gathers
 * several items into a [selection] instead.
 */
data class ContentEditState(
    val blocks: Map<Int, List<ContentTextBlock>> = emptyMap(),
    val images: Map<Int, List<ContentImage>> = emptyMap(),
    val paths: Map<Int, List<ContentPath>> = emptyMap(),
    /** The text block being retyped, or null while no editor is open. */
    val editor: TextBlockEditor? = null,
    /** The image being resized, or null while no resizer is open. Never open with [editor]. */
    val resizer: ImageResizer? = null,
    /** The vector path being reshaped, or null while no shape dialog is open. Never open with [editor] or [resizer]. */
    val shaper: PathShaper? = null,
    /**
     * The text block, image or path the next page tap moves, armed from its dialog's Move;
     * null while no move is armed. One field, so only one move is ever armed.
     * Never armed with a dialog open.
     */
    val moving: ContentTarget? = null,
    /**
     * The image a picked file replaces, set once the core recovered its
     * original and the picker is open; null otherwise. Never set with a
     * dialog open.
     */
    val replacingImage: ContentImage? = null,
    /**
     * What the next page tap adds, armed from Add text or Add image; null
     * while nothing is armed. Never armed with [moving] or a dialog open.
     */
    val adding: ContentAddition? = null,
    /** The new line being typed, or null while no insert dialog is open. */
    val inserter: TextInserter? = null,
    /**
     * Several items on one page, gathered by a marquee or a long-press and kept
     * by taps (B25 T-208), moved or deleted as one undo step; null while
     * nothing is selected. Members are held as last read. Never set with a
     * dialog open, [moving] or [adding]: every place that opens one drops it.
     */
    val selection: ContentSelection? = null,
    /**
     * Whether a clip is held for Paste content (B25 T-209). The clip itself is the
     * session's, so it outlives the document: this is only what the tiles read, set
     * when the mode opens and when a copy or cut fills the clip.
     */
    val hasClip: Boolean = false,
    /** The Bold, Italic and Underline toggles for [selection]'s text, read for the selection it names: see [selectionButtons]. */
    val selectionStyle: SelectionTextStyle? = null,
    /**
     * The one image or shape a tap picked, as last read: outlined with a handle
     * on each corner, its body dragged to move it and a corner to resize it,
     * and Edit… opens its dialog for exact sizes and the rest. Null while none
     * is. Never a text block — a tap on one opens its dialog — and never set
     * with a dialog open, a move or an insert armed, or a [selection]: each of
     * them drops it. Re-read with its page, so it follows the item it names.
     */
    val picked: ContentTarget? = null,
) {
    /** Whether nothing is open or armed, so a selection may start. */
    val idle: Boolean get() = editor == null && resizer == null && shaper == null && inserter == null &&
        moving == null && replacingImage == null && adding == null

    /** The text block an armed move will place, if what is armed is a block. */
    val movingBlock: ContentTextBlock? get() = (moving as? ContentTarget.Block)?.block

    /** The image an armed move will place, if what is armed is an image. */
    val movingImage: ContentImage? get() = (moving as? ContentTarget.Image)?.image

    /** The path an armed move will place, if what is armed is a path. */
    val movingPath: ContentPath? get() = (moving as? ContentTarget.Path)?.path
}

/** What an armed tap adds to the page, its top-left corner on the tap. */
sealed interface ContentAddition {
    /** A new line of text, typed in a dialog the tap opens. */
    data object Text : ContentAddition

    /**
     * The image [bytes] the reader chose, sized by the core. Not a data
     * class: two choices of the same file are two choices, and array
     * equality would compare contents.
     */
    class Image(val bytes: ByteArray) : ContentAddition

    /** The clip the session holds, its top-left corner on the tap: pasted at once, no dialog. */
    data object Paste : ContentAddition
}

/**
 * The insert dialog, for a line whose top-left corner is [at] on page
 * [pageIndex]. [text] and [size] start empty and at the default size and,
 * after a refusal, are what the reader typed — kept with the [error], like
 * [TextBlockEditor.text].
 */
data class TextInserter(
    val pageIndex: Int,
    val at: AnnotationPoint,
    val text: String = "",
    val size: String = pointsText(DEFAULT_INSERTED_TEXT_SIZE),
    val error: UiText? = null,
)

/**
 * The retype dialog. [text] starts as the block's and, after a refusal, is what
 * the reader typed — kept with the [error], so the one failure they can fix
 * (a character the font cannot show) is fixed by typing something else.
 * [canCheckpoint] is, as the dialog opened, whether a retyped line can be moved,
 * or a moved one retyped, without a save in between: true with nothing to undo
 * (nothing queued), else the core's answer. The dialog warns of the save only on
 * a no. [style] is what its Bold, Italic and Underline toggles show, read from
 * the core as it opened; null when a run's look cannot be read, which leaves them off.
 */
data class TextBlockEditor(
    val block: ContentTextBlock,
    val text: String = block.text,
    val error: UiText? = null,
    val canCheckpoint: Boolean = false,
    val style: TextStyleButtons? = null,
)

/**
 * The resize dialog. [width] and [height] start as the image's, in points, and
 * after a refusal are what the reader typed — kept with the [error], like
 * [TextBlockEditor.text].
 */
data class ImageResizer(
    val image: ContentImage,
    val width: String = pointsText(image.bounds.width),
    val height: String = pointsText(image.bounds.height),
    val error: UiText? = null,
)

/** What a tap in the mode landed on. */
sealed interface ContentTarget {
    data class Block(val block: ContentTextBlock) : ContentTarget
    data class Image(val image: ContentImage) : ContentTarget
    data class Path(val path: ContentPath) : ContentTarget
}

// Wording follows the Windows shell's where it has one.
internal val CONTENT_EDIT_ARMED: UiText = UiText.Resource(R.string.status_content_armed)
internal val CONTENT_EDIT_OFF: UiText = UiText.Resource(R.string.status_content_off)
internal val CONTENT_EDIT_MISSED: UiText = UiText.Resource(R.string.status_content_missed)
internal val CONTENT_EDIT_FORBIDDEN: UiText = UiText.Resource(R.string.status_content_forbidden)
internal val TEXT_UPDATED: UiText = UiText.Resource(R.string.status_content_text_updated)
internal val TEXT_DELETED: UiText = UiText.Resource(R.string.status_content_text_deleted)
internal val TEXT_MOVED: UiText = UiText.Resource(R.string.status_content_text_moved)
internal val TEXT_POSITION_UNCHANGED: UiText = UiText.Resource(R.string.status_content_text_position_unchanged)
internal val IMAGE_RESIZED: UiText = UiText.Resource(R.string.status_content_image_resized)
internal val IMAGE_PICKED: UiText = UiText.Resource(R.string.status_content_image_picked)
internal val PATH_PICKED: UiText = UiText.Resource(R.string.status_content_shape_picked)

/** An image or shape that covers most of its page: its body scrolls the list, so only the corners drag ([bodyDragAllowed]). */
internal val LARGE_PICKED: UiText = UiText.Resource(R.string.status_content_picked_large)
internal val IMAGE_SIZE_INVALID: UiText = UiText.Resource(R.string.error_content_image_size_invalid)
internal val IMAGE_MOVED: UiText = UiText.Resource(R.string.status_content_image_moved)
internal val IMAGE_POSITION_UNCHANGED: UiText = UiText.Resource(R.string.status_content_image_position_unchanged)
internal val MOVE_CANCELLED: UiText = UiText.Resource(R.string.status_content_move_cancelled)
internal val IMAGE_DELETED: UiText = UiText.Resource(R.string.status_content_image_deleted)
internal val IMAGE_REPLACED: UiText = UiText.Resource(R.string.status_content_image_replaced)
internal val IMAGE_REPLACE_CANCELLED: UiText = UiText.Resource(R.string.status_content_image_replace_cancelled)
internal val IMAGE_UNREADABLE: UiText = UiText.Resource(R.string.status_content_image_unreadable)
internal val TEXT_INSERT_PROMPT: UiText = UiText.Resource(R.string.status_content_text_insert_prompt)
internal val IMAGE_INSERT_PROMPT: UiText = UiText.Resource(R.string.status_content_image_insert_prompt)
internal val INSERT_CANCELLED: UiText = UiText.Resource(R.string.status_content_insert_cancelled)
internal val TEXT_INSERTED: UiText = UiText.Resource(R.string.status_content_text_inserted)
internal val TEXT_INSERT_EMPTY: UiText = UiText.Resource(R.string.error_content_text_empty)
internal val TEXT_SIZE_INVALID: UiText = UiText.Resource(R.string.error_content_text_size_invalid)
internal val IMAGE_INSERTED: UiText = UiText.Resource(R.string.status_content_image_inserted)

/** The size a new line starts at, in points; the Windows shell's default. */
internal const val DEFAULT_INSERTED_TEXT_SIZE = 14.0

/** What an armed move asks for; the image stays on its own page. */
internal fun imageMovePrompt(pageIndex: Int): UiText = UiText.Resource(R.string.status_content_image_move_prompt, pageIndex + 1)

/** What an armed text move asks for; the block stays on its own page. */
internal fun textMovePrompt(pageIndex: Int): UiText = UiText.Resource(R.string.status_content_text_move_prompt, pageIndex + 1)
internal val FONT_SUBSTITUTED: UiText = UiText.Resource(R.string.content_text_font_substituted)

/**
 * The core cannot re-encode a composite (CID) font, so a retype of a one-line
 * block whose first run is one — the run that takes all the text — swaps in a
 * standard font ([ContentTextBlock.retypesInInsertedFont]). Worth saying before
 * the reader types: nothing on the page tells that block apart from any other.
 */
internal val ContentTextBlock.substitutesFont: Boolean get() = retypesInInsertedFont

/**
 * The block a tap at [point] meant: one it lands inside — on any of its runs or
 * the word gap between them — else the nearest within [reach] points, a finger
 * being wider than a line of small print. Among blocks equally near (a block
 * drawn over a wider one), the smallest wins: it is the one whose edges the
 * reader can see.
 */
internal fun textBlockAt(blocks: List<ContentTextBlock>, point: AnnotationPoint, reach: Double): ContentTextBlock? =
    blocks.map { it to distance(it.bounds, point) }
        .filter { (_, distance) -> distance <= reach }
        .minWithOrNull(compareBy<Pair<ContentTextBlock, Double>> { it.second }.thenBy { it.first.bounds.width * it.first.bounds.height })
        ?.first

/**
 * What a tap at [point] meant. Text wins where the finger landed on it — a
 * caption printed over a photo — then an image the tap is inside, then a
 * path it is on, then the nearest text within [reach], then an image within
 * it, then a path. An image is a large target and text a thin one, and a
 * path is under both — the frame around a block of text — so reach only
 * rescues a tap that hit none of them.
 */
internal fun contentAt(
    blocks: List<ContentTextBlock>,
    images: List<ContentImage>,
    point: AnnotationPoint,
    reach: Double,
    paths: List<ContentPath> = emptyList(),
): ContentTarget? =
    textBlockAt(blocks, point, 0.0)?.let(ContentTarget::Block)
        ?: imageAt(images, point, 0.0)?.let(ContentTarget::Image)
        ?: pathAt(paths, point, 0.0)?.let(ContentTarget::Path)
        ?: textBlockAt(blocks, point, reach)?.let(ContentTarget::Block)
        ?: imageAt(images, point, reach)?.let(ContentTarget::Image)
        ?: pathAt(paths, point, reach)?.let(ContentTarget::Path)

private fun imageAt(images: List<ContentImage>, point: AnnotationPoint, reach: Double): ContentImage? =
    images.map { it to distance(it.bounds, point) }
        .filter { (_, distance) -> distance <= reach }
        .minWithOrNull(compareBy<Pair<ContentImage, Double>> { it.second }.thenBy { it.first.bounds.width * it.first.bounds.height })
        ?.first

/**
 * The box an image at [bounds] fills at [width] by [height] points, or null
 * for a size that is not a finite, positive number. Its top-left corner stays
 * put, like a resized form field's. Unlike a field it is not kept on the page:
 * an image may already hang off it, and the size typed is the size sent.
 */
internal fun resizedImageRect(bounds: AnnotationRect, width: Double, height: Double): AnnotationRect? {
    if (!width.isFinite() || !height.isFinite() || width <= 0.0 || height <= 0.0) return null
    return AnnotationRect(bounds.x, bounds.y + bounds.height - height, width, height)
}

/**
 * Where a tap at [tap] moves a text block, an image or a path now at [bounds]: its top-left
 * corner to the tap, its size kept — the corner a form field's move lands on
 * too. Like a resize, not kept on the page: the corner tapped is the corner sent.
 */
internal fun movedRect(bounds: AnnotationRect, tap: AnnotationPoint): AnnotationRect =
    AnnotationRect(tap.x, tap.y - bounds.height, bounds.width, bounds.height)

/**
 * Where a drag from [from] to [to] carries the top-left corner of a box at
 * [bounds]: by the finger's travel, so a box grabbed mid-way keeps its distance
 * from the finger instead of jumping to it. Sent as the tap [movedRect] reads.
 */
internal fun draggedCorner(bounds: AnnotationRect, from: AnnotationPoint, to: AnnotationPoint): AnnotationPoint =
    AnnotationPoint(bounds.x + to.x - from.x, bounds.y + bounds.height + to.y - from.y)

/** Whether a finger down at [point] grabs the box at [bounds]: inside it, or within [reach] points. */
internal fun grabs(bounds: AnnotationRect, point: AnnotationPoint, reach: Double): Boolean = distance(bounds, point) <= reach

/** The box a text block, an image or a path now fills; a path's is its geometry, not padded: see [drawnBounds]. */
internal val ContentTarget.bounds: AnnotationRect
    get() = when (this) {
        is ContentTarget.Block -> block.bounds
        is ContentTarget.Image -> image.bounds
        is ContentTarget.Path -> path.bounds
    }

/** The same item in a fresh read of its page, found by id, or null when the page no longer paints it. */
internal fun ContentTarget.reread(page: dev.vitela.pdf.core.PageContent): ContentTarget? = when (this) {
    is ContentTarget.Block -> page.blocks.firstOrNull { it.id == block.id }?.let(ContentTarget::Block)
    is ContentTarget.Image -> page.images.firstOrNull { it.id == image.id }?.let(ContentTarget::Image)
    is ContentTarget.Path -> page.paths.firstOrNull { it.id == path.id }?.let(ContentTarget::Path)
}

/** The page a text block, an image or a path is on. */
internal val ContentTarget.pageIndex: Int
    get() = when (this) {
        is ContentTarget.Block -> block.pageIndex
        is ContentTarget.Image -> image.pageIndex
        is ContentTarget.Path -> path.pageIndex
    }

/**
 * The box a new line of [size] points gets when its top-left corner is at
 * [at], or null for a size outside 1–72 pt, the Windows shell's range. The
 * core reads only its left edge, bottom edge and height — the font size — and
 * measures the width from the text itself, so the width sent is nominal.
 */
internal fun insertedTextRect(at: AnnotationPoint, size: Double): AnnotationRect? {
    if (!size.isFinite() || size < 1.0 || size > 72.0) return null
    return AnnotationRect(at.x, at.y - size, size, size)
}

/** A line the core can insert: not blank, and one line. */
internal fun insertableText(text: String): Boolean = text.isNotBlank() && '\n' !in text && '\r' !in text

private fun distance(rect: AnnotationRect, point: AnnotationPoint): Double {
    val dx = max(max(rect.x - point.x, point.x - (rect.x + rect.width)), 0.0)
    val dy = max(max(rect.y - point.y, point.y - (rect.y + rect.height)), 0.0)
    return kotlin.math.hypot(dx, dy)
}
