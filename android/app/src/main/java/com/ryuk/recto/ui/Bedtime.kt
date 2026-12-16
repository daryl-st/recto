package com.ryuk.recto.ui

import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Reading in bed: the sleep timer, and when the reader last did something.
 *
 * When the timer runs out, the screen and the voice fade out together over
 * half a minute, then reading aloud pauses and the screen is left for the
 * phone to turn off. A touch while fading means the reader is still awake,
 * so the timer starts again. A touch after that only lights the page again.
 */
class Bedtime(
    private val scope: CoroutineScope,
    private val now: () -> Long = SystemClock::elapsedRealtime,
    /** Sets how loud reading aloud is, from 0 to 1. */
    private val setVolume: (Float) -> Unit,
    /** The timer ran out: pause what moves by itself. */
    private val onSleep: () -> Unit,
) {
    /** When the timer runs out, in [now]; null for off. */
    var sleepAt by mutableStateOf<Long?>(null)
        private set

    /** How far the screen has faded, from 0 to 1. */
    var fade by mutableFloatStateOf(0f)
        private set

    /** The timer ran out and nothing was touched since. */
    var isAsleep by mutableStateOf(false)
        private set

    /** The last touch, page turn or key, in [now]. */
    var lastActive by mutableLongStateOf(now())
        private set

    /** The length of the timer that runs, or 0. */
    var length by mutableLongStateOf(0L)
        private set
    private var timer: Job? = null

    /** Call on every touch or move while reading. */
    fun touched() {
        lastActive = now()
        when {
            isAsleep -> {
                isAsleep = false
                fade = 0f
            }
            fade > 0f -> start(length)
            else -> {}
        }
    }

    /** Off, then 15, 30 and 60 minutes, then off again. */
    fun nextTimer() {
        val left = sleepAt?.let { it - now() }
        val next = TIMERS.firstOrNull { left == null || it > left + 60_000 }
        if (next == null) stop() else start(next)
    }

    /** Starts a timer of [length], or stops it for null. */
    fun choose(length: Long?) = if (length == null) stop() else start(length)

    fun stop() {
        timer?.cancel()
        timer = null
        sleepAt = null
        length = 0
        fade = 0f
        isAsleep = false
        setVolume(1f)
    }

    private fun start(length: Long) {
        timer?.cancel()
        this.length = length
        fade = 0f
        isAsleep = false
        setVolume(1f)
        sleepAt = now() + length
        timer = scope.launch {
            delay(length - FADE)
            val started = now()
            while (true) {
                val share = ((now() - started).toFloat() / FADE).coerceIn(0f, 1f)
                fade = share
                setVolume(1f - share)
                if (share >= 1f) break
                delay(STEP)
            }
            onSleep()
            setVolume(1f)
            sleepAt = null
            this@Bedtime.length = 0
            isAsleep = true
        }
    }

    companion object {
        val TIMERS = listOf(15, 30, 60).map { it * 60_000L }
        const val FADE = 30_000L
        private const val STEP = 100L
    }
}
