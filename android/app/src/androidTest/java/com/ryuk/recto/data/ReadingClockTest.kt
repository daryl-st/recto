package com.ryuk.recto.data

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import com.ryuk.recto.core.Steady

@RunWith(AndroidJUnit4::class)
class ReadingClockTest {
    private var time = 1_000L
    private val saved = ArrayList<Pair<Long, Long>>()
    private val steady = ArrayList<Pair<Long, Steady>>()
    private val clock = ReadingClock({ time }) { book, seconds, read ->
        if (seconds > 0) saved += book to seconds
        if (read.wordSeconds > 0 || read.charSeconds > 0) steady += book to read
    }

    /** Words read steadily, and the seconds they took. */
    private fun words() = steady.sumOf { it.second.words } to steady.sumOf { it.second.wordSeconds }
    private fun chars() = steady.sumOf { it.second.chars } to steady.sumOf { it.second.charSeconds }

    /** A page of [words] turned after [seconds]. */
    private fun page(words: Int, seconds: Long, unspaced: Int = 0) = after(seconds) {
        clock.tick()
        clock.moved(words, time, unspaced)
    }

    private fun after(seconds: Long, what: () -> Unit) {
        time += seconds * 1000
        what()
    }

    @Test
    fun countsReadingButNotAbsence() {
        clock.start(7)
        after(40, clock::tick)
        after(10, clock::pause)
        after(5000, clock::resume)
        after(20, clock::tick)
        after(3600, clock::stop)
        assertEquals(listOf(7L to 40L, 7L to 10L, 7L to 200L), saved)
    }

    @Test
    fun ignoresWhatHappensWithoutABook() {
        clock.resume()
        after(50, clock::tick)
        after(50, clock::pause)
        assertEquals(emptyList<Pair<Long, Long>>(), saved)
    }

    @Test
    fun nothingCountsWhileTheAppIsAway() {
        clock.start(7)
        clock.pause()
        after(60, clock::tick)
        after(60, clock::stop)
        assertEquals(60L, saved.sumOf { it.second })
    }

    @Test
    fun learnsTheSpeedFromSteadyReading() {
        clock.start(7)
        // A page of 250 words a minute, three times: 750 words in 3 minutes.
        repeat(3) { page(250, 60) }
        // Skimming ten pages in ten seconds, then a jump: no words.
        repeat(10) { page(250, 1) }
        after(2) { clock.moved(-1, time) }
        // Looking at a picture for two minutes without moving on.
        page(0, 120)
        repeat(3) { page(250, 60) }
        after(1) { clock.stop() }
        assertEquals(1_500L to 360L, words())
    }

    @Test
    fun dropsOnlyThePagesThatWereNotRead() {
        clock.start(7)
        repeat(6) { page(250, 60) }
        // Looked away for nearly three minutes, under the old limit.
        page(250, 170)
        // Skimmed at three times the usual speed.
        page(250, 20)
        repeat(2) { page(250, 60) }
        clock.stop()
        assertEquals(2_000L to 480L, words())
    }

    @Test
    fun aSlowReaderIsNotTakenForPausing() {
        clock.start(7)
        repeat(8) { page(100, 100) }
        clock.stop()
        assertEquals(800L to 800L, words())
    }

    @Test
    fun scrollingGathersLinesIntoPieces() {
        clock.start(7)
        // A line of ten words every 2.4 seconds while scrolling: 250 words a minute.
        repeat(40) {
            time += 2_400
            clock.tick()
            clock.moved(10, time)
        }
        clock.stop()
        assertEquals(400L to 96L, words())
    }

    @Test
    fun chineseAndJapaneseCountInCharacters() {
        clock.start(7)
        repeat(6) { page(300, 60, unspaced = 300) }
        // A page with a few Latin words among the characters is still read in characters.
        page(300, 60, unspaced = 280)
        clock.stop()
        assertEquals(0L to 0L, words())
        assertEquals(2_100L to 420L, chars())
    }

    @Test
    fun theSpeedLearnedInOneBookJudgesTheNext() {
        clock.start(7)
        repeat(5) { page(250, 60) }
        clock.start(8)
        page(250, 60)
        page(250, 170)
        clock.stop()
        assertEquals(mapOf(7L to 1_250L, 8L to 250L), steady.groupBy({ it.first }, { it.second.words }).mapValues { it.value.sum() })
    }
}
