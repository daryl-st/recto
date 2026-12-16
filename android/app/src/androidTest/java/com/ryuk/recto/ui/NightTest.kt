package com.ryuk.recto.ui

import androidx.compose.ui.graphics.Color
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.ryuk.recto.data.MOST_SHADE
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class NightTest {
    @Test
    fun slidingGoesOnBelowThePhonesDarkest() {
        var level = 0.3f
        repeat(40) { level = slide(level, 0.1f) }
        assertEquals(DARKEST - MOST_SHADE, level, 0.0001f)
        assertEquals(MOST_SHADE, shadeAt(level), 0.0001f)
        // Half a screen back up lightens half the shade.
        repeat(5) { level = slide(level, -0.1f) }
        assertEquals(MOST_SHADE / 2, shadeAt(level), 0.01f)
        // The rest of the way leaves the shade before it brightens.
        repeat(6) { level = slide(level, -0.1f) }
        assertEquals(0f, shadeAt(level), 0.0001f)
        assertEquals(0f, shadeAt(0.5f), 0f)
        assertEquals(1f, slide(0.9f, -1f), 0f)
    }

    @Test
    fun theFilterWarmsAndDarkens() {
        assertEquals(Color.White, NightFilter().over(Color.White))
        val warm = NightFilter(warmth = 1f).over(Color.White)
        assertTrue(warm.red > warm.green && warm.green > warm.blue)
        assertEquals(0.4f, NightFilter(shade = 0.6f).over(Color.White).red, 0.001f)
    }

    @Test
    fun theTimerFadesThenSleeps() = runTest {
        val volumes = mutableListOf<Float>()
        var sleeps = 0
        val bedtime = Bedtime(backgroundScope, { testScheduler.currentTime }, { volumes += it }) { sleeps++ }
        bedtime.nextTimer()
        assertEquals(15 * 60_000L, bedtime.length)
        advanceTimeBy(15 * 60_000L - Bedtime.FADE - 1_000)
        assertEquals(0f, bedtime.fade)
        advanceTimeBy(1_000 + Bedtime.FADE / 2)
        assertEquals(0.5f, bedtime.fade, 0.02f)
        assertEquals(0.5f, volumes.last(), 0.02f)
        advanceTimeBy(Bedtime.FADE)
        assertTrue(bedtime.isAsleep)
        assertEquals(1, sleeps)
        assertNull(bedtime.sleepAt)
        assertEquals(1f, volumes.last())
        // A touch after that brings the page back, with the timer off.
        bedtime.touched()
        assertFalse(bedtime.isAsleep)
        assertEquals(0f, bedtime.fade)
        assertEquals(0L, bedtime.length)
    }

    @Test
    fun aTouchWhileFadingStartsTheTimerAgain() = runTest {
        val bedtime = Bedtime(backgroundScope, { testScheduler.currentTime }, {}) {}
        bedtime.choose(Bedtime.TIMERS[0])
        advanceTimeBy(Bedtime.TIMERS[0] - Bedtime.FADE / 2)
        assertTrue(bedtime.fade > 0f)
        bedtime.touched()
        assertEquals(0f, bedtime.fade)
        assertEquals(testScheduler.currentTime + Bedtime.TIMERS[0], bedtime.sleepAt)
        // Going round the choices ends with none.
        repeat(3) { bedtime.nextTimer() }
        assertNull(bedtime.sleepAt)
    }
}
