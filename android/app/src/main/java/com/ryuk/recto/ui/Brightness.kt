package com.ryuk.recto.ui

import android.content.Context
import android.provider.Settings.System as SystemSettings
import android.view.Window
import android.view.WindowManager.LayoutParams
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.unit.dp
import com.ryuk.recto.data.Settings
import kotlin.math.abs

/** Applies the chosen brightness while reading, and the phone's own elsewhere. */
@Composable
fun ScreenBrightness(window: Window, value: Float?) = LaunchedEffect(window, value) {
    window.attributes = window.attributes.apply { screenBrightness = value ?: LayoutParams.BRIGHTNESS_OVERRIDE_NONE }
}

/**
 * Sliding a finger along the left edge changes the brightness. It is taken
 * before the page sees it, but only once it clearly goes up or down.
 */
fun Modifier.brightnessEdge(settings: Settings, context: Context, onChanging: (Boolean) -> Unit) = pointerInput(settings) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        if (!settings.edgeBrightness || down.position.x > EDGE.toPx()) return@awaitEachGesture
        var moved = Offset.Zero
        var isSliding = false
        var level = 0f
        try {
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                if (!change.pressed || event.changes.size > 1 && !isSliding) break
                val step = change.positionChange()
                moved += step
                if (!isSliding && moved.getDistance() > viewConfiguration.touchSlop) {
                    if (abs(moved.y) < 2 * abs(moved.x)) break
                    isSliding = true
                    level = settings.brightness ?: systemBrightness(context)
                    onChanging(true)
                }
                if (isSliding) {
                    // Finer where it is dark, which is where it matters.
                    level = (level - step.y / size.height * (0.4f + level)).coerceIn(DARKEST, 1f)
                    settings.dim(level, isFinal = false)
                    change.consume()
                }
            }
        } finally {
            if (isSliding) {
                settings.dim(level)
                onChanging(false)
            }
        }
    }
}

/** What the phone uses now, as far as it tells. */
private fun systemBrightness(context: Context) =
    (SystemSettings.getInt(context.contentResolver, SystemSettings.SCREEN_BRIGHTNESS, 128) / 255f).coerceIn(DARKEST, 1f)

@Composable
fun BrightnessLevel(visible: Boolean, level: Float, modifier: Modifier) = AnimatedVisibility(
    visible, modifier, enter = fadeIn(tween(100)), exit = fadeOut(tween(300)),
) {
    Box(
        Modifier.width(6.dp).height(160.dp).clip(CircleShape).background(palette.surface).border(1.dp, palette.line, CircleShape),
        Alignment.BottomCenter,
    ) { Box(Modifier.fillMaxWidth().fillMaxHeight(level).background(palette.accent)) }
}

private val EDGE = 32.dp
private const val DARKEST = 0.01f
