package com.ryuk.recto.speech

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import com.ryuk.recto.ui.OpenBook
import com.ryuk.recto.ui.Place
import java.util.Locale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore

/** Something that can speak. It reports back on the main thread. */
interface Voice {
    interface Listener {
        fun onStart(id: String)

        /** Reached the character at [offset] of what it was given. Not every voice tells. */
        fun onProgress(id: String, offset: Int)
        fun onDone(id: String)
        fun onFailed(id: String)
    }

    var listener: Listener?

    /** Says [text] after everything it was given before. */
    fun say(text: String, id: String)
    fun hush()
}

/**
 * Reads a book aloud and keeps the page with the voice. Whoever turns the page
 * or jumps elsewhere takes the voice along.
 */
class Narrator(
    private val scope: CoroutineScope,
    private val voice: Voice,
    /** Slides to the next page if someone is looking. Returns false if not. */
    private val slide: () -> Boolean,
    private val onFinished: (hasFailed: Boolean) -> Unit,
) : Voice.Listener {
    var isActive by mutableStateOf(false)
        private set
    var isPlaying by mutableStateOf(false)
        private set

    /** What is being said, or will be said next. */
    var spoken by mutableStateOf<Sentence?>(null)
        private set

    private var reader: OpenBook? = null
    private var locale = Locale.getDefault()
    private var watching: Job? = null
    private var feeding: Job? = null

    /** Marks what belongs to the present run; reports about older ones are ignored. */
    private var run = 0
    private val waiting = LinkedHashMap<String, Sentence>()
    private var room = Semaphore(AHEAD)
    private var isFed = false
    private var failures = 0

    /** Runs for a moment after asking for the next page. */
    private var turning: Job? = null

    fun start(reader: OpenBook, locale: Locale) {
        stop()
        this.reader = reader
        this.locale = locale
        voice.listener = this
        isActive = true
        failures = 0
        play(reader.readingFrom.chapter, reader.readingFrom.offset)
        watching = scope.launch {
            snapshotFlow { if (reader.isPaged) Triple(reader.jumps, reader.position.chapter, reader.here?.start) else Triple(reader.jumps, 0u, 0) }
                .drop(1)
                .collect { onMoved() }
        }
    }

    fun pause() {
        if (!isPlaying) return
        isPlaying = false
        silence()
    }

    fun resume() {
        val reader = reader ?: return
        if (isPlaying) return
        val next = spoken
        if (next != null) play(next.chapter, next.start, exactly = true) else play(reader.readingFrom.chapter, reader.readingFrom.offset)
    }

    /** Says the present sentence again, as the voice has changed. */
    fun refresh() {
        if (!isPlaying) return
        isPlaying = false
        resume()
    }

    fun stop() {
        if (!isActive) return
        isActive = false
        isPlaying = false
        silence()
        watching?.cancel()
        spoken = null
        reader = null
    }

    private fun silence() {
        run++
        feeding?.cancel()
        turning?.cancel()
        waiting.clear()
        voice.hush()
    }

    private fun onMoved() {
        val reader = reader ?: return
        val now = spoken ?: return
        if (reader.shows(now.chapter, now.start, now.end)) return
        if (isPlaying) play(reader.readingFrom.chapter, reader.readingFrom.offset) else spoken = null
    }

    private fun play(chapter: Int, offset: Int, exactly: Boolean = false) {
        val reader = reader ?: return
        silence()
        isPlaying = true
        isFed = false
        room = Semaphore(AHEAD)
        val run = run
        val room = room
        feeding = scope.launch {
            var number = 0
            for (index in chapter until reader.info.chapterWeights.size) {
                val all = sentences(index, reader.prose(index), locale)
                // A page often starts in the middle of a sentence. Begin with the first whole one.
                val first = if (index > chapter) 0 else all.indexOfFirst { it.start >= offset }.let { next ->
                    val within = all.indexOfFirst { it.end > offset }
                    if (exactly || next < 0 || !reader.shows(index, all[next].start, all[next].end)) within else next
                }
                if (first < 0) continue
                for (sentence in all.subList(first, all.size)) {
                    room.acquire()
                    val id = "$run:${number++}"
                    waiting[id] = sentence
                    voice.say(sentence.text, id)
                }
            }
            isFed = true
            if (waiting.isEmpty()) finish(hasFailed = number == 0)
        }
    }

    private fun finish(hasFailed: Boolean) {
        stop()
        onFinished(hasFailed)
    }

    override fun onStart(id: String) {
        val sentence = waiting[id] ?: return
        failures = 0
        spoken = sentence
        follow(sentence.chapter, sentence.start)
    }

    override fun onProgress(id: String, offset: Int) {
        val sentence = waiting[id] ?: return
        follow(sentence.chapter, (sentence.start + offset).coerceAtMost(sentence.end - 1))
    }

    private fun follow(chapter: Int, offset: Int) {
        val reader = reader ?: return
        if (reader.shows(chapter, offset, offset + 1)) return
        // Turning takes a moment. It must not be asked for twice, but again if nothing came of it.
        if (turning?.isActive == true) return
        turning = scope.launch { delay(PATIENCE) }
        reader.readOn(Place(chapter, offset), slide)
    }

    override fun onDone(id: String) {
        if (waiting.remove(id) == null) return
        room.release()
        if (isFed && waiting.isEmpty()) finish(hasFailed = false)
    }

    override fun onFailed(id: String) {
        if (waiting.remove(id) == null) return
        // One strange sentence can be left out, but not all of them.
        if (++failures >= 3) return finish(hasFailed = true)
        room.release()
        if (isFed && waiting.isEmpty()) finish(hasFailed = false)
    }

    private companion object {
        /** Sentences the voice gets in advance, so that there are no gaps. */
        const val AHEAD = 3
        const val PATIENCE = 1_000L
    }
}
