package com.ryuk.recto.ui

import android.view.KeyEvent
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow

/** Turns pages with the volume keys, a keyboard or a remote control. */
class PageKeys(private val usesVolume: () -> Boolean) {
    private val requests = MutableSharedFlow<Int>(extraBufferCapacity = 2)

    /** 1 for the next page, -1 for the previous one. */
    val turns: SharedFlow<Int> = requests

    /** True while a page is on screen with nothing over it. */
    var isListening = false

    /** False while the app is not on the screen. */
    var isVisible = true

    /** Slides to the next page. Returns false if nobody would see it. */
    fun slide() = isListening && isVisible && requests.tryEmit(1)

    /** Returns true if the key is taken, so the volume stays as it is. */
    fun onKey(code: Int, isDown: Boolean, repeat: Int): Boolean {
        if (!isListening) return false
        val direction = when (code) {
            KeyEvent.KEYCODE_VOLUME_DOWN -> if (usesVolume()) 1 else return false
            KeyEvent.KEYCODE_VOLUME_UP -> if (usesVolume()) -1 else return false
            KeyEvent.KEYCODE_PAGE_DOWN, KeyEvent.KEYCODE_SPACE -> 1
            KeyEvent.KEYCODE_PAGE_UP -> -1
            else -> return false
        }
        // Held down, pages follow at a pace that can still be followed.
        if (isDown && repeat % 6 == 0) requests.tryEmit(direction)
        return true
    }
}
