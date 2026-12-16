package com.ryuk.recto.ui

import android.content.Context
import android.provider.Settings.System as SystemSettings
import android.view.Window
import android.view.WindowManager.LayoutParams
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.unit.dp
import com.ryuk.recto.data.Settings
import kotlin.math.abs
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import com.ryuk.recto.data.MOST_SHADE

/** Applies the chosen brightness while reading, and the phone's own elsewhere. */
@Composable
fun ScreenBrightness(window: Window, value: Float?) = LaunchedEffect(window, value) {
    window.attributes = window.attributes.apply { screenBrightness = value ?: LayoutParams.BRIGHTNESS_OVERRIDE_NONE }
}

/**
 * Sliding a finger up or down the left side changes the brightness: along a
 * quarter of the screen when pages turn, and only along the edge when they
 * scroll, where sliding moves the text. It is taken before the page sees it,
 * but only once it clearly goes up or down, and never after a hold has
 * started selecting. Below the darkest the phone can do, the page itself
 * darkens.
 */
fun Modifier.brightnessEdge(settings: Settings, context: Context, isWide: Boolean, onChanging: (Boolean) -> Unit) = pointerInput(settings, isWide) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        val width = if (isWide) size.width * WIDE_EDGE else EDGE.toPx()
        if (!settings.edgeBrightness || down.position.x > width) return@awaitEachGesture
        var moved = Offset.Zero
        var isSliding = false
        var level = 0f
        try {
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                if (!change.pressed || event.changes.size > 1 && !isSliding) break
                // Held still long enough to select a word: that is not for us.
                if (!isSliding && change.uptimeMillis - down.uptimeMillis > viewConfiguration.longPressTimeoutMillis) break
                val step = change.positionChange()
                moved += step
                if (!isSliding && moved.getDistance() > viewConfiguration.touchSlop) {
                    if (abs(moved.y) < 2 * abs(moved.x)) break
                    isSliding = true
                    level = settings.brightness?.let { it - settings.shade } ?: systemBrightness(context)
                    onChanging(true)
                }
                if (isSliding) {
                    level = slide(level, step.y / size.height)
                    settings.dim(level.coerceAtLeast(DARKEST), shadeAt(level), isFinal = false)
                    change.consume()
                }
            }
        } finally {
            if (isSliding) {
                settings.dim(level.coerceAtLeast(DARKEST), shadeAt(level))
                onChanging(false)
            }
        }
    }
}

/**
 * The level after the finger moved down by [share] of the screen. Finer where
 * it is dark, which is where it matters. Below [DARKEST] it goes on into
 * the shade.
 */
internal fun slide(level: Float, share: Float) =
    (level - share * if (level < 0f) SHADE_SPEED else 0.4f + level).coerceIn(DARKEST - MOST_SHADE, 1f)

/** In the shade, one slide the height of the screen covers it all. */
private const val SHADE_SPEED = MOST_SHADE

/** How much black covers the page at a level below the phone's darkest. */
internal fun shadeAt(level: Float) = (DARKEST - level).coerceIn(0f, MOST_SHADE)

/** Warmth and darkness laid over what is read, and over its sheets. */
@Immutable
data class NightFilter(val warmth: Float = 0f, val shade: Float = 0f) {
    val isOff get() = warmth <= 0f && shade <= 0f

    /** What [color] looks like under the filter, for surfaces drawn by others. */
    fun over(color: Color): Color {
        val tint = tint()
        val dark = 1f - shade
        return Color(color.red * tint.red * dark, color.green * tint.green * dark, color.blue * tint.blue * dark, color.alpha)
    }

    /** Multiplying by this keeps red, and takes away blue more than green. */
    fun tint() = Color(1f, 1f - 0.16f * warmth, 1f - 0.52f * warmth)
}

val LocalNightFilter = staticCompositionLocalOf { NightFilter() }

/** Draws [filter] over everything inside. */
fun Modifier.nightFilter(filter: NightFilter) = if (filter.isOff) this else drawWithContent {
    drawContent()
    if (filter.warmth > 0f) drawRect(filter.tint(), blendMode = BlendMode.Multiply)
    if (filter.shade > 0f) drawRect(Color.Black.copy(alpha = filter.shade))
}

/** What the phone uses now, as far as it tells. */
private fun systemBrightness(context: Context) =
    (SystemSettings.getInt(context.contentResolver, SystemSettings.SCREEN_BRIGHTNESS, 128) / 255f).coerceIn(DARKEST, 1f)

@Composable
fun BrightnessLevel(visible: Boolean, brightness: Float, shade: Float, modifier: Modifier) = AnimatedVisibility(
    visible, modifier, enter = fadeIn(tween(100)), exit = fadeOut(tween(300)),
) {
    val colors = palette
    // The phone's own range above the mark, the darker shade below it.
    val floor = MOST_SHADE / (1f - DARKEST + MOST_SHADE)
    val level = ((brightness - shade - (DARKEST - MOST_SHADE)) / (1f - DARKEST + MOST_SHADE)).coerceIn(0f, 1f)
    Canvas(Modifier.width(6.dp).height(200.dp)) {
        val radius = CornerRadius(size.width / 2)
        drawRoundRect(colors.surface, cornerRadius = radius)
        drawRoundRect(colors.accent, Offset(0f, size.height * (1f - level)), Size(size.width, size.height * level), radius)
        drawRoundRect(colors.line, cornerRadius = radius, style = Stroke(1.dp.toPx()))
        val y = size.height * (1f - floor)
        drawLine(colors.ink, Offset(-3.dp.toPx(), y), Offset(size.width + 3.dp.toPx(), y), 1.5.dp.toPx())
    }
}

private val EDGE = 32.dp
private const val WIDE_EDGE = 0.28f
internal const val DARKEST = 0.01f
