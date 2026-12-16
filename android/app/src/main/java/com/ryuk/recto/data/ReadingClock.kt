package com.ryuk.recto.data

import com.ryuk.recto.core.Steady

/**
 * Measures how long someone reads. Only time between signs of life counts, so
 * a phone left lying open adds a few minutes at most.
 *
 * It also learns how fast they read, from the words they move past. The moves
 * are gathered into pieces of about a page, and each piece is held up against
 * the reader's own recent speed: one that took far longer than it should was
 * a pause, and one far quicker was skimming or a jump. Those add time but no
 * words, and the pieces around them still count. Pages without words, such as
 * pictures, are left out of the speed.
 *
 * Chinese and Japanese are read in characters, so they keep a speed of their own.
 */
class ReadingClock(
    private val now: () -> Long,
    private val save: (book: Long, seconds: Long, steady: Steady) -> Unit,
) {
    private var book = 0L
    private var last = 0L
    private var unsaved = 0L

    /** When the place last moved, and the piece read since the last one was judged. */
    private var lastMove = 0L
    private var pieceWords = 0L
    private var pieceUnspaced = 0L
    private var pieceTime = 0L

    private val spaced = Script(slowest = 40, fastest = 1_200)
    private val unspaced = Script(slowest = 60, fastest = 2_000)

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
     * The place moved on past [words] words at the moment [at], [unspaced] of
     * them Chinese or Japanese characters. Fewer than none means it moved in a
     * way that is not reading, such as a jump.
     */
    fun moved(words: Int, at: Long = now(), unspaced: Int = 0) {
        if (book == 0L || lastMove == Long.MAX_VALUE) return
        val spent = at - lastMove
        lastMove = at
        if (words < 0 || spent !in 0..LONGEST) return forget()
        // A page without words, such as a picture, says nothing about the
        // speed, and its time must not go to the page after it.
        if (words == 0 && spent > PICTURE) return judge()
        pieceWords += words
        pieceUnspaced += unspaced.coerceIn(0, words)
        pieceTime += spent
        if (pieceWords >= PIECE) judge()
    }

    /** Hands the piece read so far to its script, if it is long enough to say anything. */
    private fun judge() {
        if (pieceWords >= PIECE / 2) {
            val script = if (pieceUnspaced * 2 > pieceWords) unspaced else spaced
            script.add(pieceWords, pieceTime)
        }
        forget()
    }

    private fun forget() {
        pieceWords = 0
        pieceUnspaced = 0
        pieceTime = 0
    }

    /** The app left the screen. [resume] goes on. */
    fun pause() {
        tick()
        if (lastMove != Long.MAX_VALUE) judge()
        flush()
        last = Long.MAX_VALUE
        lastMove = Long.MAX_VALUE
    }

    fun resume() {
        last = now()
        lastMove = last
    }

    fun stop() {
        if (book == 0L) return
        pause()
        // Pieces still waiting to be judged belong to this book.
        spaced.waiting.clear()
        unspaced.waiting.clear()
        book = 0
    }

    private fun flush() {
        val seconds = unsaved / 1000
        val (words, wordSeconds) = spaced.take()
        val (chars, charSeconds) = unspaced.take()
        if (seconds > 0 || wordSeconds > 0 || charSeconds > 0) {
            save(book, seconds, Steady(words, wordSeconds, chars, charSeconds))
        }
        unsaved -= seconds * 1000
    }

    /** One way of writing: what is known of its speed, and what was read steadily in it. */
    private class Script(val slowest: Long, val fastest: Long) {
        /** Per minute, of the latest pieces that could be reading at all. */
        private val rates = ArrayDeque<Long>()
        /** Pieces read before there was a speed to hold them up against. */
        val waiting = ArrayList<LongArray>()
        private var words = 0L
        private var time = 0L

        fun add(amount: Long, spent: Long) {
            val rate = if (spent > 0) amount * 60_000 / spent else Long.MAX_VALUE
            // Far outside any reading: not worth keeping, even to learn from.
            if (rate !in slowest..fastest) return
            rates.addLast(rate)
            if (rates.size > RATES) rates.removeFirst()
            if (waiting.size < RATES) waiting += longArrayOf(amount, spent)
            val usual = usual() ?: return
            for ((pieceAmount, pieceSpent) in waiting) {
                // How long it would take at the usual speed.
                val expected = pieceAmount * 60_000 / usual
                if (pieceSpent >= expected * SKIMMED && pieceSpent <= expected * PAUSED) {
                    words += pieceAmount
                    time += pieceSpent
                }
            }
            waiting.clear()
        }

        /** The middle of the recent speeds, which a few pauses or skims do not move. */
        private fun usual(): Long? = if (rates.size < ENOUGH) null else rates.sorted()[rates.size / 2]

        /** What was read in whole seconds, and forgets it. */
        fun take(): Pair<Long, Long> {
            val seconds = time / 1000
            if (seconds == 0L) return 0L to 0L
            val out = words to seconds
            words = 0
            time -= seconds * 1000
            return out
        }
    }

    private companion object {
        /** Longer than most people take for one page. */
        const val LONGEST = 3 * 60_000L
        const val SAVED_EVERY = 30_000L

        /** Longer than a glance at a line without words while scrolling. */
        const val PICTURE = 10_000L

        /** Words in a piece: about a page, or a few lines scrolled. */
        const val PIECE = 80L

        /** Pieces needed before their speed is trusted, and how many recent ones it comes from. */
        const val ENOUGH = 5
        const val RATES = 21

        /** Longer than this many times the usual is a pause; shorter than this, skimming. */
        const val PAUSED = 2.5
        const val SKIMMED = 0.4
    }
}
