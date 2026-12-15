package com.ryuk.recto.data

/**
 * Measures how long someone reads. Only time between signs of life counts, so
 * a phone left lying open adds a few minutes at most.
 *
 * It also learns how fast they read, from the words they move past. Words
 * count only in stretches of steady reading: skimming, jumping and long
 * pauses add time but no words.
 */
class ReadingClock(
    private val now: () -> Long,
    private val save: (book: Long, seconds: Long, words: Long, wordSeconds: Long) -> Unit,
) {
    private var book = 0L
    private var last = 0L
    private var unsaved = 0L

    /** When the place last moved, and what has been read since the last steady stretch was taken. */
    private var lastMove = 0L
    private var pendingWords = 0L
    private var pendingTime = 0L
    private var unsavedWords = 0L
    private var unsavedWordTime = 0L

    fun start(book: Long) {
        stop()
        this.book = book
        last = now()
        lastMove = last
    }

    /** Call whenever the reader does something. */
    fun tick() {
        if (book == 0L) return
        val time = now()
        unsaved += (time - last).coerceIn(0, LONGEST)
        last = time
        if (unsaved >= SAVED_EVERY) flush()
    }

    /**
     * The place moved on past [words] words at the moment [at]. Fewer than
     * none means it moved in a way that is not reading, such as a jump.
     */
    fun moved(words: Int, at: Long = now()) {
        if (book == 0L || lastMove == Long.MAX_VALUE) return
        val spent = at - lastMove
        lastMove = at
        if (words < 0 || spent !in 0..LONGEST) return forget()
        pendingWords += words
        pendingTime += spent
        if (pendingTime < STRETCH) return
        val perMinute = pendingWords * 60_000 / pendingTime
        if (perMinute in SLOWEST..FASTEST) {
            unsavedWords += pendingWords
            unsavedWordTime += pendingTime
        }
        forget()
    }

    private fun forget() {
        pendingWords = 0
        pendingTime = 0
    }

    /** The app left the screen. [resume] goes on. */
    fun pause() {
        tick()
        flush()
        last = Long.MAX_VALUE
        lastMove = Long.MAX_VALUE
        forget()
    }

    fun resume() {
        last = now()
        lastMove = last
    }

    fun stop() {
        if (book == 0L) return
        pause()
        book = 0
    }

    private fun flush() {
        val seconds = unsaved / 1000
        val wordSeconds = unsavedWordTime / 1000
        if (seconds > 0 || wordSeconds > 0) save(book, seconds, if (wordSeconds > 0) unsavedWords else 0, wordSeconds)
        unsaved -= seconds * 1000
        if (wordSeconds > 0) {
            unsavedWords = 0
            unsavedWordTime -= wordSeconds * 1000
        }
    }

    private companion object {
        /** Longer than most people take for one page. */
        const val LONGEST = 3 * 60_000L
        const val SAVED_EVERY = 30_000L

        /** Long enough that a page turned early or late evens out. */
        const val STRETCH = 20_000L

        /** Words a minute that are still reading, not looking at a picture or skimming. */
        const val SLOWEST = 40L
        const val FASTEST = 1_200L
    }
}
