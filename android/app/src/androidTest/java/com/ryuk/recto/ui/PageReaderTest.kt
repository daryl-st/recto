package com.ryuk.recto.ui

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Rect
import androidx.core.graphics.createBitmap
import com.ryuk.recto.core.Annotation
import com.ryuk.recto.core.BookException
import com.ryuk.recto.core.BookInfo
import com.ryuk.recto.core.BookInterface
import com.ryuk.recto.core.Chapter
import com.ryuk.recto.core.Drawing
import com.ryuk.recto.core.Found
import com.ryuk.recto.core.Mentions
import com.ryuk.recto.core.LinkTarget
import com.ryuk.recto.core.Page
import com.ryuk.recto.core.PageLink
import com.ryuk.recto.core.PageText
import com.ryuk.recto.core.Pages
import com.ryuk.recto.core.Position
import com.ryuk.recto.core.TocEntry
import com.ryuk.recto.core.Viewport
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PageReaderTest {
    /** A comic of red pages of 200 by 300, where null is a damaged page. */
    private class FakeComic(val pages: List<Boolean>) : BookInterface {
        private val image = ByteArrayOutputStream().also {
            createBitmap(200, 300).apply { eraseColor(Color.RED) }.compress(Bitmap.CompressFormat.PNG, 100, it)
        }.toByteArray()

        override fun page(index: UInt) = if (pages[index.toInt()]) Page(200f, 300f, "$index.png") else throw BookException.Malformed("broken")
        override fun resource(path: String) = image
        override fun info() = BookInfo(
            "T", emptyList(), null, null, null, listOf(TocEntry("Part 2", 0u, 5u, null)), pages.map { 1uL }, Pages(true),
        )
        override fun note(link: String, label: String) = null
        override fun resolveLink(link: String) = LinkTarget(2u, null)
        override fun fingerprint() = "f"
        override fun chapter(index: UInt): Chapter = Chapter(emptyList(), emptyList(), 0u)
        override fun find(text: String, chapters: List<UInt>, limit: UInt) = Found(emptyList(), 0u)
        override fun mentions(text: String, beforeChapter: UInt, beforeOffset: UInt, kept: UInt) = Mentions(null, emptyList(), 0u, 0u)
        override fun relocate(position: Position) = 0u
        override fun relocateAnnotations(annotations: List<Annotation>) = emptyList<Annotation>()
        override fun renderPage(index: UInt, view: Viewport, address: ULong, length: ULong, drawing: Drawing) = throw BookException.NotFound("")
        override fun pageText(index: UInt) = PageText("", emptyList())
        override fun pageLinks(index: UInt) = emptyList<PageLink>()
    }

    private val saved = ArrayList<Pair<Int, Float>>()

    /** The reader lives on the main thread. */
    private fun onReader(pages: List<Boolean> = List(10) { true }, start: Int = 0, goal: Place? = null, test: suspend (PageReader) -> Unit) = runBlocking {
        withContext(Dispatchers.Main) {
            val book = FakeComic(pages)
            val reader = PageReader(book, book.info(), Position(start.toUInt(), 0u, "", 2u), 2u, this, goal = goal) { position, progress ->
                saved += position.chapter.toInt() to progress
            }
            test(reader)
            reader.close()
        }
    }

    @Test
    fun turnsAndSaves() = onReader(List(3) { true }) { reader ->
        assertFalse(reader.turn(-1))
        assertTrue(reader.turn(1) && reader.turn(1))
        assertFalse(reader.turn(1))
        assertEquals(listOf(1 to 1f / 3, 2 to 1f), saved)
        assertTrue(reader.isRightToLeft)
        assertEquals("3 of 3", reader.label(reader.progress()))
    }

    @Test
    fun jumpsAndGoesBack() = onReader(start = 4) { reader ->
        assertEquals("", reader.title())
        reader.open(reader.info.toc[0])
        assertEquals(5 to "Part 2", reader.current to reader.title())
        assertEquals(4u, reader.origin?.chapter)
        reader.goBack()
        assertEquals(4, reader.current)
        assertNull(reader.origin)
        reader.seek(1f)
        assertEquals(9, reader.current)
    }

    @Test
    fun lookingAtAPlaceDoesNotLoseTheOwnOne() = onReader(start = 1, goal = Place(6, 0)) { reader ->
        assertEquals(6, reader.current)
        assertEquals(1u, reader.origin?.chapter)
        assertTrue(saved.isEmpty())
        reader.turn(1)
        assertEquals(7, saved.last().first)
    }

    @Test
    fun decodesPagesAndParts() = onReader { reader ->
        reader.measure(0)
        assertEquals(1.5f, reader.proportion(0), 0.001f)
        val whole = reader.picture(reader.whole(0, 100))!!
        assertEquals(100 to 150, whole.width to whole.height)
        val part = reader.picture(Piece(0, 400, Rect(50, 100, 250, 200)), keeps = false)!!
        assertEquals(200 to 100, part.width to part.height)
        assertEquals(Color.RED, part.copy(Bitmap.Config.ARGB_8888, false).getPixel(100, 50))
        assertNotNull(reader.ready(reader.whole(0, 100)))
        assertFalse(reader.hasText)
    }

    @Test
    fun damagedPagesDoNotStopTheOthers() = onReader(listOf(true, false, true)) { reader ->
        for (page in 0..2) reader.picture(reader.whole(page, 100))
        reader.measure(1)
        assertEquals(listOf(false, true, false), (0..2).map(reader::isBroken))
        assertFalse(reader.failed)
    }
}
