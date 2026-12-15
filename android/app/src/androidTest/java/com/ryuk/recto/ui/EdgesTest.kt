package com.ryuk.recto.ui

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class EdgesTest {
    private val white = 0xFFFFFFFF.toInt()
    private val black = 0xFF000000.toInt()

    private fun page(width: Int, height: Int, paper: Int = white, ink: (Int, Int) -> Boolean) =
        IntArray(width * height) { if (ink(it % width, it / width)) black else paper }

    @Test
    fun findsTheText() {
        // Text from 20% to 80% across and 10% to 90% down.
        val found = edges(page(200, 300) { x, y -> x in 40..159 && y in 30..269 }, 200, 300)
        assertEquals(0.175f, found.left, 0.01f)
        assertEquals(0.825f, found.right, 0.01f)
        assertTrue(found.top < 0.1f && found.bottom > 0.9f)
    }

    @Test
    fun keepsPagesWithLittleEdge() {
        assertEquals(PageReader.WHOLE, edges(page(200, 300) { x, y -> x in 6..193 && y in 6..293 }, 200, 300))
    }

    @Test
    fun keepsEmptyAndSpeckledPages() {
        assertEquals(PageReader.WHOLE, edges(page(200, 300) { _, _ -> false }, 200, 300))
        assertEquals(PageReader.WHOLE, edges(page(200, 300) { x, y -> x == 100 && y == 150 }, 200, 300))
    }

    @Test
    fun takesTheCornersAsPaper() {
        val gray = 0xFFE0D8C8.toInt()
        val found = edges(page(200, 300, gray) { x, y -> x in 40..159 && y in 30..269 }, 200, 300)
        assertTrue(found.left > 0.1f && found.right < 0.9f)
    }

    @Test
    fun ignoresALineAtTheEdge() {
        val found = edges(page(200, 300) { x, y -> x == 0 || (x in 40..159 && y in 30..269) }, 200, 300)
        assertTrue(found.left > 0.1f)
    }
}
