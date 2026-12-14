package com.ryuk.recto.data

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ReadingClockTest {
    private var time = 1_000L
    private val saved = ArrayList<Pair<Long, Long>>()
    private val clock = ReadingClock({ time }) { book, seconds -> saved += book to seconds }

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
}
