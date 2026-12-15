package com.ryuk.recto.layout

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.RectF
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.ryuk.recto.core.Align
import com.ryuk.recto.core.Block
import com.ryuk.recto.core.BlockKind
import com.ryuk.recto.core.BlockStyle
import com.ryuk.recto.core.Chapter
import com.ryuk.recto.core.Span
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class LinesTest {
    private val format = PageFormat(900, 1500, 45f, 2.5f, Locale.ENGLISH)

    private fun page(text: String, align: Align? = null, locale: Locale = Locale.ENGLISH, spans: List<Span> = emptyList()): Page {
        val style = BlockStyle(align, null, null, null, 0f, 0f, 1f, false)
        val before = Block(BlockKind.Paragraph, style, "Before.", emptyList(), 0u)
        // The second paragraph has a first-line indent.
        val block = Block(BlockKind.Paragraph, style, text, spans, 8u)
        val chapter = Chapter(listOf(before, block), emptyList(), (8 + text.length).toUInt())
        return Typesetter(format.copy(locale = locale)) { null }.pages(0, chapter).first()
    }

    private fun draw(page: Page): Bitmap = Bitmap.createBitmap(page.format.width, page.format.height, Bitmap.Config.ARGB_8888).also {
        it.eraseColor(Color.WHITE)
        page.draw(Canvas(it), Color.BLACK, Color.BLACK, Color.BLACK, emptyMap())
    }

    private fun Bitmap.ink(left: Float, right: Float, area: RectF): Int {
        var count = 0
        for (x in left.toInt().coerceAtLeast(0) until right.toInt().coerceAtMost(width)) {
            for (y in area.top.toInt().coerceAtLeast(0) until area.bottom.toInt()) if (Color.red(getPixel(x, y)) < 128) count++
        }
        return count
    }

    /** Gaps between words must be empty, and words must fill their area. */
    private fun check(page: Page, text: String, lean: Int = 12) {
        val bitmap = draw(page)
        var gaps = 0
        for (i in text.indices) {
            if (text[i] != ' ') continue
            for (area in page.areas(8 + i, 9 + i)) {
                assertTrue("gap $i is ${area.width()} wide", area.width() > 4)
                val inset = area.width() * 0.25f
                // Letters such as f lean over the edge a little.
                val ink = bitmap.ink(area.left + inset, area.right - inset, area)
                assertTrue("$ink pixels in gap $i of $area", ink <= lean)
                gaps++
            }
        }
        assertTrue(gaps > 20)
        for (word in Regex("\\S+").findAll(text)) {
            for (area in page.areas(8 + word.range.first, 9 + word.range.last)) {
                val em = page.format.textSize
                assertTrue("no ink at the left of ${word.value}", bitmap.ink(area.left, area.left + em * 0.5f, area) > 0)
                assertTrue("no ink at the right of ${word.value}", bitmap.ink(area.right - em * 0.5f, area.right, area) > 0)
            }
        }
    }

    private val english = "It was the best of times, it was the worst of times, it was the age of wisdom and incomprehensibilities, ".repeat(4).trim()

    @Test
    fun areasFitJustifiedText() = check(page(english), english)

    @Test
    fun areasFitStyledText() {
        val italics = Regex("wisdom and|best of").findAll(english).map { Span(it.range.first.toUInt(), it.range.last.toUInt() + 1u, 3u, null) }
        // Italic letters lean further into a narrow gap than upright ones.
        check(page(english, spans = italics.toList()), english, lean = 32)
    }

    @Test
    fun areasFitCentredText() = check(page(english, Align.CENTER), english)

    @Test
    fun areasFitTextFromRightToLeft() {
        val hebrew = "כל בני האדם נולדו בני חורין ושווים בערכם ובזכויותיהם כולם חוננו בתבונה ובמצפון ".repeat(4).trim()
        check(page(hebrew, locale = Locale.forLanguageTag("he")), hebrew)
    }

    @Test
    fun touchesFindTheWordBeneath() {
        for (align in listOf(null, Align.START)) {
            val page = page(english, align)
            for (word in Regex("[A-Za-z]+").findAll(english)) {
                val range = 8 + word.range.first..8 + word.range.last + 1
                val areas = page.areas(range.first, range.last)
                // A hyphenated word has two parts; both lead to all of it.
                for (area in areas) assertEquals(range, page.wordAt(area.centerX(), area.centerY(), 10f))
            }
            assertNull(page.wordAt(400f, 1480f, 10f))
        }
    }

    @Test
    fun offsetsAndAreasAgree() {
        val page = page(english)
        for (i in 8 until 8 + english.length) {
            val area = page.areas(i, i + 1).firstOrNull() ?: continue
            assertEquals(i, page.offsetNear(area.left + area.width() * 0.2f, area.centerY()))
        }
    }

    @Test
    fun wordsAreFoundInHugeParagraphs() {
        val text = "word and another ".repeat(20_000)
        assertEquals("another", text.substring(wordIn(text, 170_011, Locale.ENGLISH)!!.let { it.first until it.last }))
        assertEquals("word", text.substring(wordIn(text, 0, Locale.ENGLISH)!!.let { it.first until it.last }))
        assertNull(wordIn("… — …", 2, Locale.ENGLISH))
        assertEquals(0..5, wordIn("don’t!", 6, Locale.ENGLISH))
    }
}
