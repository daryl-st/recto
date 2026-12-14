package com.ryuk.recto.ui

import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import kotlin.math.pow
import kotlinx.coroutines.delay

/** Lets the text move by itself, so both hands are free. */
class AutoScroll(private val step: () -> Int = { SPEEDS.first }) {
    var isOn by mutableStateOf(false)
        private set
    var isPaused by mutableStateOf(false)
        private set

    /** Something lies over the page. The text waits, and then goes on by itself. */
    var isCovered by mutableStateOf(false)

    /** In dp for each second. Every step is a quarter faster, which feels even. */
    val speed get() = 10f * 1.25f.pow(step() - 1)
    val isMoving get() = isOn && !isPaused && !isCovered

    fun start() {
        isOn = true
        isPaused = false
    }

    fun toggle() {
        isPaused = !isPaused
    }

    fun stop() {
        isOn = false
    }

    companion object {
        val SPEEDS = 1..12
    }
}

/** Moves [list] while nothing else does. A finger on the page always wins. */
@Composable
fun Scrolling(auto: AutoScroll, list: LazyListState, zoom: () -> Float = { 1f }) {
    val density = LocalDensity.current
    val view = LocalView.current
    val isMoving = auto.isMoving
    DisposableEffect(view, isMoving) {
        // Nobody touches the screen, but someone is reading it.
        if (isMoving) view.keepScreenOn = true
        onDispose { view.keepScreenOn = false }
    }
    LaunchedEffect(list, isMoving) {
        if (!isMoving) return@LaunchedEffect
        var before = withFrameNanos { it }
        var stuck = 0
        while (true) {
            val now = withFrameNanos { it }
            // After a delay it must go on softly, not jump.
            val seconds = ((now - before) / 1e9f).coerceAtMost(0.05f)
            before = now
            if (list.isScrollInProgress) continue
            list.dispatchRawDelta(auto.speed * density.density * seconds / zoom())
            if (list.canScrollForward) {
                stuck = 0
            } else {
                // The end of the book, unless the next chapter is still being laid out.
                if (++stuck > 4) return@LaunchedEffect auto.stop()
                delay(500)
                before = withFrameNanos { it }
            }
        }
    }
}
