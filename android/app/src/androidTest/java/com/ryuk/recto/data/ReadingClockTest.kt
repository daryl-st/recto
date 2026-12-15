package com.ryuk.recto.data

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ReadingClockTest {
    private var time = 1_000L
    private val saved = ArrayList<Pair<Long, Long>>()
    private val words = ArrayList<Pair<Long, Long>>()
    private val clock = ReadingClock({ time }) { book, seconds, read, wordSeconds ->
        if (seconds > 0) saved += book to seconds
        if (wordSeconds > 0) words += read to wordSeconds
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
        repeat(3) { after(60) { clock.tick(); clock.moved(250, time) } }
        // Skimming ten pages in ten seconds, then a jump: no words.
        repeat(10) { after(1) { clock.moved(250, time) } }
        after(2) { clock.moved(-1, time) }
        // Looking at a picture for two minutes without moving on.
        after(120) { clock.tick(); clock.moved(0, time) }
        after(1) { clock.stop() }
        assertEquals(750L to 180L, words.sumOf { it.first } to words.sumOf { it.second })
    }
}
