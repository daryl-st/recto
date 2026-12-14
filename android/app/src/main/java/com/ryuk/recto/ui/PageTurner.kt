package com.ryuk.recto.ui

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.background
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.launch

/**
 * Pages lie in a stack: turning slides the top one away to the left and shows
 * the next one lying still beneath it.
 *
 * A turn commits at once and the animation only catches up, so quick taps and
 * swipes are never ignored. [offset] is how far the pages are from rest:
 * negative while the current page leaves, positive while the previous one is
 * still covering it.
 */
private class TurnerState(private val scope: CoroutineScope) {
    var offset by mutableFloatStateOf(0f)
    var width = 1f
    private var settling: Job? = null

    fun hold() = settling?.cancel()

    fun drag(delta: Float, hasPrevious: Boolean, hasNext: Boolean) {
        val blocked = if (offset + delta < 0) !hasNext else !hasPrevious
        // Resist at the first and last page.
        offset = (offset + if (blocked) delta * 0.12f else delta).coerceIn(-width, width)
    }

    fun turn(direction: Int, velocity: Float, commit: (Int) -> Boolean) {
        if (commit(direction)) offset = (offset + direction * width).coerceIn(-width, width)
        settle(velocity)
    }

    fun settle(velocity: Float) {
        settling?.cancel()
        settling = scope.launch {
            animate(offset, 0f, velocity, spring(Spring.DampingRatioNoBouncy, SETTLE_STIFFNESS, 0.5f)) { value, _ ->
                offset = value
            }
        }
    }

    private companion object {
        const val SETTLE_STIFFNESS = 320f
    }
}

@Composable
fun <T : Any> PageTurner(
    previous: T?,
    current: T,
    next: T?,
    onTurn: (Int) -> Boolean,
    /** Returns true if the tap hit something on the page, such as a link. */
    onTap: (Offset) -> Boolean,
    onMiddleTap: () -> Unit,
    /** Handles touches before the page turns. */
    gestures: Modifier,
    modifier: Modifier = Modifier,
    /** Pages to turn without a touch: 1 slides the page away to the left, -1 back. */
    turns: Flow<Int> = emptyFlow(),
    /** Which way touching each side turns. */
    left: Int = -1,
    right: Int = 1,
    content: @Composable (T) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val fling = with(LocalDensity.current) { 400.dp.toPx() }
    val state = remember { TurnerState(scope) }
    val hasPrevious by rememberUpdatedState(previous != null)
    val hasNext by rememberUpdatedState(next != null)
    val turn by rememberUpdatedState(onTurn)
    val tap by rememberUpdatedState(onTap)
    val middleTap by rememberUpdatedState(onMiddleTap)
    val sides by rememberUpdatedState(left to right)
    LaunchedEffect(turns) { turns.collect { state.turn(it, 0f, turn) } }

    Box(
        modifier
            .fillMaxSize()
            .onSizeChanged { state.width = it.width.toFloat() }
            .draggable(
                rememberDraggableState { state.drag(it, hasPrevious, hasNext) },
                Orientation.Horizontal,
                onDragStarted = { state.hold() },
                onDragStopped = { velocity ->
                    val far = state.width * 0.35f
                    val offset = state.offset
                    when {
                        offset < 0 && (velocity < -fling || offset < -far && velocity < fling) -> state.turn(1, velocity, turn)
                        offset > 0 && (velocity > fling || offset > far && velocity > -fling) -> state.turn(-1, velocity, turn)
                        else -> state.settle(velocity)
                    }
                },
            )
            .pointerInput(Unit) {
                // Holding is for selecting, and letting go then must not turn the page.
                detectTapGestures(onLongPress = {}) { position ->
                    when {
                        tap(position) -> {}
                        position.x < size.width * 0.28f -> state.turn(sides.first, 0f, turn)
                        position.x > size.width * 0.72f -> state.turn(sides.second, 0f, turn)
                        else -> middleTap()
                    }
                }
            }
            .then(gestures),
    ) {
        // Whole pixels only: between them, fine detail in pictures shimmers.
        // Bottom of the stack first. Keys let a page keep its drawing as it moves.
        for ((slot, page) in listOf(1 to next, 0 to current, -1 to previous)) {
            if (page == null) continue
            key(page) {
                Box(Modifier.fillMaxSize().graphicsLayer { translationX = min(0f, slot * state.width + state.offset).roundToInt().toFloat() }) {
                    content(page)
                }
            }
        }
        // Soft shadow along the edge of the moving page.
        Box(
            Modifier
                .fillMaxHeight()
                .width(14.dp)
                .graphicsLayer {
                    val offset = state.offset
                    translationX = if (offset < 0) state.width + offset else max(offset, 0f)
                    alpha = min(1f, abs(offset) / (state.width * 0.08f))
                }
                .background(SHADOW),
        )
    }
}

private val SHADOW = Brush.horizontalGradient(listOf(Color(0x2E1A0E05), Color(0x001A0E05)))
