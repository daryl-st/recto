package com.ryuk.recto.data

/**
 * Measures how long someone reads. Only time between signs of life counts, so
 * a phone left lying open adds a few minutes at most.
 */
class ReadingClock(private val now: () -> Long, private val save: (book: Long, seconds: Long) -> Unit) {
    private var book = 0L
    private var last = 0L
    private var unsaved = 0L

    fun start(book: Long) {
        stop()
        this.book = book
        last = now()
    }

    /** Call whenever the reader does something. */
    fun tick() {
        if (book == 0L) return
        val time = now()
        unsaved += (time - last).coerceIn(0, LONGEST)
        last = time
        if (unsaved >= SAVED_EVERY) flush()
    }

    /** The app left the screen. [resume] goes on. */
    fun pause() {
        tick()
        flush()
        last = Long.MAX_VALUE
    }

    fun resume() {
        last = now()
    }

    fun stop() {
        if (book == 0L) return
        pause()
        book = 0
    }

    private fun flush() {
        val seconds = unsaved / 1000
        if (seconds > 0) save(book, seconds)
        unsaved -= seconds * 1000
    }

    private companion object {
        /** Longer than most people take for one page. */
        const val LONGEST = 3 * 60_000L
        const val SAVED_EVERY = 30_000L
    }
}
