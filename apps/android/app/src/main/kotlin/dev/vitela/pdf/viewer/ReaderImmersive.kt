package dev.vitela.pdf.viewer

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.statusBarsIgnoringVisibility
import androidx.compose.foundation.layout.union
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

/**
 * Hides the status and navigation bars while [hidden], and brings them back
 * when it is not or when the reader leaves the screen. A swipe from the edge
 * shows them for a moment, over the page, without ending full-screen reading.
 */
@Composable
internal fun SystemBarsHidden(hidden: Boolean) {
    val view = LocalView.current
    DisposableEffect(view, hidden) {
        val window = view.context.findActivity()?.window ?: return@DisposableEffect onDispose { }
        val controller = WindowCompat.getInsetsController(window, view)
        if (hidden) {
            controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            controller.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            controller.show(WindowInsetsCompat.Type.systemBars())
        }
        onDispose { if (hidden) controller.show(WindowInsetsCompat.Type.systemBars()) }
    }
}

private tailrec fun Context.findActivity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.findActivity()
    else -> null
}

/**
 * How far the page list is padded at its top in full screen so the page under
 * the reader's eye stays put: the chrome that hid ended [chromeBottomPx] down
 * the window, and the chips and banner that stay now start under the status
 * bar's inset, [statusInsetPx] — measured ignoring whether the bar shows, so
 * it holds still while the bar slides away. The list's own padding moves
 * every page by as much, at the top of the document as anywhere in it, in the
 * same frame the chrome goes; scrolling then uses the whole screen.
 */
internal fun immersiveTopCompensation(immersive: Boolean, chromeBottomPx: Int, statusInsetPx: Int): Int =
    if (immersive) (chromeBottomPx - statusInsetPx).coerceAtLeast(0) else 0

/**
 * The status bar's and a display cutout's height at the top, in px, whether
 * the bar shows or not: where full screen keeps the chips and the banner, out
 * from under the camera, without moving them as the bar slides away.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun statusAndCutoutTopPx(): Int =
    WindowInsets.statusBarsIgnoringVisibility.union(WindowInsets.displayCutout).getTop(LocalDensity.current)
