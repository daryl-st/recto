package com.ryuk.recto.ui

import androidx.test.ext.junit.runners.AndroidJUnit4
import com.ryuk.recto.core.BookTime
import com.ryuk.recto.core.Period
import com.ryuk.recto.core.ReadingDay
import com.ryuk.recto.core.Totals
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.Month
import java.time.YearMonth
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ReviewTest {
    private fun day(date: String) = LocalDate.parse(date).toEpochDay()

    private fun book(id: Long, seconds: Long) = BookTime(id, "Book $id", "", seconds, 0, 0, 0, 0, 0)

    @Test
    fun streaksCountDaysInARow() {
        assertEquals(0, longestStreak(emptyList()))
        assertEquals(1, longestStreak(listOf(5)))
        assertEquals(3, longestStreak(listOf(9, 1, 2, 3, 7, 8, 2)))
        // The first of two equal runs, and where it ends.
        assertEquals(3 to 3L, longestRun(listOf(1, 2, 3, 7, 8, 9)))
        assertEquals(0 to null, longestRun(emptyList()))
    }

    @Test
    fun aMonthComesToItsFacts() {
        // Three Sundays and a Monday in November 2026, the second Sunday the longest.
        val days = listOf("2026-11-01" to 600L, "2026-11-08" to 3_000L, "2026-11-09" to 300L, "2026-11-15" to 900L)
            .map { (date, seconds) -> ReadingDay(day(date), seconds) }
        val period = Period(
            Totals(4_800, 12_000, 2_400, 0, 0, 4), days, listOf(book(2, 4_000), book(3, 30)), listOf(book(2, 9_000)), 5,
        )
        val review = monthReview(period, YearMonth.of(2026, 11))
        assertEquals(30, review.ofDays)
        assertEquals(4, review.days)
        assertEquals(2, review.streak)
        assertEquals(DayOfWeek.SUNDAY, review.weekday)
        assertEquals(LocalDate.of(2026, 11, 8) to 3_000L, review.busiest)
        assertNull(review.month)
        // Less than a minute does not count as read the most.
        assertEquals(listOf(2L), review.books.map { it.id })
        assertEquals(300L, review.speed?.perMinute)
        assertEquals(5L, review.highlights)
        assertTrue(review.name.endsWith("2026"))
        // A month has a part for each day.
        assertEquals(30, review.parts.size)
        assertEquals(3_000L, review.parts[7])
    }

    @Test
    fun aYearKnowsItsBusiestMonth() {
        val days = listOf("2026-03-02" to 100L, "2026-07-01" to 5_000L, "2026-07-02" to 100L).map { (d, s) -> ReadingDay(day(d), s) }
        val review = yearReview(Period(Totals(5_200, 0, 0, 0, 0, 3), days, emptyList(), emptyList(), 0), 2026)
        assertEquals(365, review.ofDays)
        assertEquals(Month.JULY, review.month)
        assertEquals(12, review.parts.size)
        assertEquals(5_100L, review.parts[6])
        assertEquals(LocalDate.of(2026, 7, 2).toEpochDay(), review.streakEnd)
        assertEquals(7, review.byWeekday.size)
        // Too few days to have a day of the week.
        assertNull(review.weekday)
        assertNull(review.speed)
    }
}
