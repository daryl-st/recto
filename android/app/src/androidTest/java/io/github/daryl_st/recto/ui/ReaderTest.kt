package io.github.daryl_st.recto.ui

import androidx.test.ext.junit.runners.AndroidJUnit4
import io.github.daryl_st.recto.core.Anchor
import io.github.daryl_st.recto.core.Annotation
import io.github.daryl_st.recto.core.Block
import io.github.daryl_st.recto.core.BlockKind
import io.github.daryl_st.recto.core.BlockStyle
import io.github.daryl_st.recto.core.BookException
import io.github.daryl_st.recto.core.BookInfo
import io.github.daryl_st.recto.core.BookInterface
import io.github.daryl_st.recto.core.Chapter
import io.github.daryl_st.recto.core.Drawing
import io.github.daryl_st.recto.core.Found
import io.github.daryl_st.recto.core.LinkTarget
import io.github.daryl_st.recto.core.Note
import io.github.daryl_st.recto.core.PageLink
import io.github.daryl_st.recto.core.Position
import io.github.daryl_st.recto.core.Viewport
import io.github.daryl_st.recto.layout.Link
import io.github.daryl_st.recto.layout.Page
import io.github.daryl_st.recto.layout.PageFormat
import java.util.Locale
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class ReaderTest {
    private val format = PageFormat(900, 1500, 45f, 2.5f, Locale.ENGLISH)

    /** Chapter sizes in paragraphs; null cannot be read. */
    private class FakeBook(vararg val sizes: Int?) : BookInterface {
        override fun chapter(index: UInt): Chapter {
            val size = sizes[index.toInt()] ?: throw BookException.Malformed("broken")
            var start = 0
            val blocks = List(size) { i ->
                val text = "Chapter $index paragraph $i " + "with a good many words in it ".repeat(6)
                Block(
                    BlockKind.Paragraph, BlockStyle(null, null, null, null, 0f, 0f, 1f, false), text, emptyList(), start.toUInt(),
                ).also { start += text.length + 1 }
            }
            return Chapter(blocks, blocks.map { Anchor("p${it.start}", it.start) }, (start - 1).coerceAtLeast(0).toUInt())
        }

        override fun info() = BookInfo("T", emptyList(), "en", null, null, emptyList(), sizes.map { 100uL }, null)
        override fun relocate(position: Position) = 777u
        override fun note(link: String, label: String): Note? {
            if (label != "1") return null
            val text = chapter(2u)
            return Note(2u, Chapter(text.blocks.subList(3, 5), emptyList(), text.length))
        }

        override fun resolveLink(link: String) = LinkTarget(2u, link)
        override fun fingerprint() = "f"
        override fun find(text: String, chapters: List<UInt>, limit: UInt) = Found(emptyList(), 0u)
        override fun relocateAnnotations(annotations: List<Annotation>) = emptyList<Annotation>()
        override fun resource(path: String) = throw BookException.NotFound("")
        override fun page(index: UInt) = throw BookException.NotFound("")
        override fun renderPage(index: UInt, view: Viewport, address: ULong, length: ULong, drawing: Drawing) = throw BookException.NotFound("")
        override fun pageText(index: UInt) = throw BookException.NotFound("")
        override fun pageLinks(index: UInt) = emptyList<PageLink>()
    }

    private val saved = ArrayList<Pair<Position, Float>>()

    private fun TestScope.reader(book: FakeBook, chapter: Int = 0, offset: Int = 0, quote: String = "", normalizer: UInt = 2u) =
        Reader(
            book, book.info(), Position(chapter.toUInt(), offset.toUInt(), quote, normalizer), 2u, this,
            worker = StandardTestDispatcher(testScheduler),
        ) { position, progress -> saved += position to progress }.also {
            it.setFormat(format)
            advanceUntilIdle()
        }

    private fun walk(reader: Reader, direction: Int, scope: TestScope): List<Page> {
        val pages = arrayListOf(reader.current!!)
        while (reader.turn(direction)) {
            pages += reader.current!!
            scope.advanceUntilIdle()
        }
        return pages
    }

    @Test
    fun walksTheWholeBookBothWaysWithoutGaps() = runTest {
        val reader = reader(FakeBook(5, 0, null, 60, 1))
        val forward = walk(reader, 1, this)
        assertEquals(listOf(0, 3, 4), forward.map { it.chapter }.distinct())
        forward.zipWithNext { a, b -> if (a.chapter == b.chapter) assertEquals(a.end, b.start) else assertEquals(0, b.start) }
        assertEquals(1f, saved.last().second)
        val back = walk(reader, -1, this)
        assertEquals(forward.map { it.chapter to it.start }, back.reversed().map { it.chapter to it.start })
        assertEquals(0f, saved.last().second)
    }

    @Test
    fun opensInTheMiddleAndReachesBothEnds() = runTest {
        val length = FakeBook(80).chapter(0u).length.toInt()
        val reader = reader(FakeBook(80), offset = length / 2)
        val page = reader.current!!
        assertTrue(length / 2 in page.start until page.end)
        assertNotNull(reader.previous)
        assertNotNull(reader.next)
        assertEquals(page.start, reader.previous!!.end)
        assertEquals(0, walk(reader, -1, this).last().start)
    }

    @Test
    fun changingTheTextSizeKeepsThePlace() = runTest {
        val reader = reader(FakeBook(3, 80), chapter = 1, offset = 5000)
        for (size in listOf(60f, 30f, 80f, 45f)) {
            reader.setFormat(format.copy(textSize = size))
            advanceUntilIdle()
            assertEquals(5000u, reader.position.offset)
            assertTrue(5000 in reader.current!!.start until reader.current!!.end)
        }
        // Reopening shows the same line at the top as before.
        assertEquals(1u to 5000u, saved.last().first.let { it.chapter to it.offset })
    }

    @Test
    fun quotesMatchTheText() = runTest {
        val book = FakeBook(40)
        val reader = reader(book)
        reader.turn(1)
        val text = book.chapter(0u).blocks.joinToString("\n") { it.text }
        val place = saved.last().first
        assertEquals(text.substring(place.offset.toInt()).take(40), place.quote)
        assertEquals(2u, place.normalizer)
    }

    @Test
    fun oldPositionsAreFoundAgainOnce() = runTest {
        val reader = reader(FakeBook(40), offset = 3000, quote = "some old text", normalizer = 1u)
        assertEquals(777u, reader.position.offset)
        assertEquals(2u, reader.position.normalizer)
        // Without a quote there is nothing to look for.
        assertEquals(3000u, reader(FakeBook(40), offset = 3000, normalizer = 1u).position.offset)
    }

    @Test
    fun scrollTilesAreContiguousAndFollowTheReader() = runTest {
        val reader = reader(FakeBook(30, 30, 30), chapter = 1, offset = 2500)
        reader.setFormat(format.copy(continuous = true))
        advanceUntilIdle()
        fun check() {
            val tiles = reader.tiles
            assertTrue(tiles.any { it === reader.current })
            tiles.zipWithNext { a, b ->
                if (a.chapter == b.chapter) assertEquals(a.end, b.start) else assertEquals(a.chapter + 1, b.chapter)
            }
            assertEquals(tiles.size, tiles.distinctBy { it.chapter to it.start }.size)
        }
        check()
        assertEquals(setOf(0, 1, 2), reader.tiles.map { it.chapter }.toSet())
        val last = reader.tiles.last()
        reader.scrolledTo(last, 0)
        advanceUntilIdle()
        check()
        assertEquals(last.start.toUInt(), reader.position.offset)
        assertEquals(setOf(1, 2), reader.tiles.map { it.chapter }.toSet())
    }

    @Test
    fun jumpsAndSeeks() = runTest {
        val reader = reader(FakeBook(30, 30, 30))
        val anchor = FakeBook(30, 30, 30).chapter(2u).anchors[12]
        reader.follow(Link(anchor.id, "there"))
        advanceUntilIdle()
        assertEquals(2u to anchor.offset, reader.position.let { it.chapter to it.offset })
        reader.seek(0.5f)
        advanceUntilIdle()
        assertEquals(1u, reader.position.chapter)
        assertEquals(0.5f, reader.progress(), 0.05f)
        reader.seek(1f)
        advanceUntilIdle()
        assertEquals(1f, reader.progress())
        assertFalse(reader.turn(1))
    }

    @Test
    fun linksLeadBack() = runTest {
        val reader = reader(FakeBook(30, 30, 30), offset = 1500)
        val start = reader.position
        reader.follow(Link("p0", "there"))
        advanceUntilIdle()
        assertTrue(reader.isAway && reader.position.chapter == 2u)
        reader.goBack()
        advanceUntilIdle()
        assertFalse(reader.isAway)
        assertEquals(start.chapter to start.offset, reader.position.let { it.chapter to it.offset })
        // Reading on there ends the visit.
        reader.follow(Link("p0", "there"))
        advanceUntilIdle()
        repeat(3) { assertTrue(reader.turn(1)) }
        assertFalse(reader.isAway)
        assertNotNull(reader.origin)
    }

    @Test
    fun footnotesOpenOverThePage() = runTest {
        val reader = reader(FakeBook(30, 30, 30), offset = 1500)
        val page = reader.current
        reader.follow(Link("note", "1"))
        advanceUntilIdle()
        val note = reader.note!!
        assertTrue(page === reader.current && reader.origin == null)
        assertTrue(note.tiles.first().text.startsWith("Chapter 2 paragraph 3"))
        assertTrue(note.tiles.last().text.contains("paragraph 4"))
        reader.closeNote()
        assertNull(reader.note)
    }

    @Test
    fun lookingSomethingUpKeepsTheReadingPlace() = runTest {
        val reader = reader(FakeBook(30, 30, 30), offset = 1500)
        val before = saved.last()
        for (continuous in listOf(false, true)) {
            reader.setFormat(format.copy(continuous = continuous))
            advanceUntilIdle()
            reader.goTo(Place(2, 2000))
            advanceUntilIdle()
            reader.goTo(Place(1, 2100))
            advanceUntilIdle()
            val page = reader.current!!
            assertTrue(page.chapter == 1 && 2100 in page.start until page.end)
            assertEquals(before.first, saved.last().first)
            assertEquals(1500u, reader.origin!!.offset)
            reader.goBack()
            advanceUntilIdle()
            assertEquals(0u to 1500u, reader.position.let { it.chapter to it.offset })
            assertNull(reader.origin)
        }
        // Reading on from there moves the place.
        reader.setFormat(format)
        advanceUntilIdle()
        reader.goTo(Place(2, 2000))
        advanceUntilIdle()
        reader.turn(1)
        assertEquals(2u, saved.last().first.chapter)
    }

    @Test
    fun opensAtASearchResultWithoutLosingThePlace() = runTest {
        val book = FakeBook(30, 30)
        val reader = Reader(
            book, book.info(), Position(0u, 900u, "", 2u), 2u, this, worker = StandardTestDispatcher(testScheduler), goal = Place(1, 3000),
        ) { position, progress -> saved += position to progress }
        reader.setFormat(format)
        advanceUntilIdle()
        assertTrue(reader.current!!.let { it.chapter == 1 && 3000 in it.start until it.end })
        assertTrue(saved.isEmpty())
        reader.goBack()
        advanceUntilIdle()
        assertEquals(900u, saved.last().first.offset)
    }

    @Test
    fun annotationsHoldTheExactText() = runTest {
        val book = FakeBook(40)
        val reader = reader(book)
        val text = book.chapter(0u).blocks.joinToString("\n") { it.text }
        val made = reader.annotate(5, 0, 150, 420)
        assertEquals(text.substring(150, 420), made.quote)
        assertEquals(text.substring(150, 190), reader.annotate(5, 0, 150, 150).quote)
        assertEquals(150u to 420u, made.start to made.end)
    }

    @Test
    fun booksWithNothingToShow() = runTest {
        val reader = reader(FakeBook(0, null))
        assertNull(reader.current)
        assertTrue(reader.failed)
    }
}
