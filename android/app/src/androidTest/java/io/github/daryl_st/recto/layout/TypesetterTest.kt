package io.github.daryl_st.recto.layout

import android.util.Size
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.github.daryl_st.recto.core.Align
import io.github.daryl_st.recto.core.Block
import io.github.daryl_st.recto.core.BlockKind
import io.github.daryl_st.recto.core.BlockStyle
import io.github.daryl_st.recto.core.Chapter
import java.util.Locale
import kotlin.random.Random
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TypesetterTest {
    private val format = PageFormat(900, 1500, 45f, 2.5f, Locale.ENGLISH)
    private val plain = BlockStyle(null, null, null, null, 0f, 0f, 1f, false)

    private fun typesetter(format: PageFormat = this.format) = Typesetter(format) { path ->
        when (path) {
            "tall" -> Size(300, 5000)
            "small" -> Size(100, 80)
            else -> null
        }
    }

    private fun chapter(vararg blocks: Pair<BlockKind, String>, style: BlockStyle = plain): Chapter {
        var start = 0
        val list = blocks.map { (kind, text) ->
            Block(kind, style, text, emptyList(), start.toUInt()).also { start += text.length + 1 }
        }
        return Chapter(list, emptyList(), (start - 1).coerceAtLeast(0).toUInt())
    }

    private fun words(random: Random, count: Int) =
        List(count) { "lorem ipsum dolor consectetur sit amet adipiscing".split(" ").random(random) }.joinToString(" ")

    private fun mixed(seed: Int): Chapter {
        val random = Random(seed)
        return chapter(
            *Array(80) {
                when (random.nextInt(10)) {
                    0 -> BlockKind.Heading(random.nextInt(1, 7).toUByte()) to words(random, 4)
                    1 -> BlockKind.Image(listOf("tall", "small", "missing").random(random), "") to "￼"
                    2 -> BlockKind.Separator to "￼"
                    3 -> BlockKind.Quote to words(random, 30)
                    4 -> BlockKind.ListItem(2u, "1.") to words(random, 12)
                    else -> BlockKind.Paragraph to words(random, random.nextInt(1, 220))
                }
            },
        )
    }

    private fun List<Page>.breaks() = map { it.start to it.end }

    private fun check(pages: List<Page>, from: Int, until: Int) {
        assertEquals(from, pages.first().start)
        assertEquals(until, pages.last().end)
        pages.zipWithNext { a, b -> assertEquals(a.end, b.start) }
        for (page in pages) {
            assertTrue(page.start < page.end)
            for (item in page.items) {
                val height = when (item) {
                    is TextItem -> item.height
                    is ImageItem -> item.height
                    is RuleItem -> 2
                }
                assertTrue("overflows: ${item.y} + $height", item.y >= 0 && item.y + height <= format.height)
            }
        }
    }

    @Test
    fun pagesCoverEverythingOnceAndFit() {
        for (seed in 1..8) for (continuous in listOf(false, true)) {
            val chapter = mixed(seed)
            val pages = typesetter(format.copy(continuous = continuous)).pages(0, chapter).toList()
            check(pages, 0, chapter.length.toInt() + 1)
            // Every text line appears exactly once.
            val lines = pages.flatMap { it.items }.filterIsInstance<TextItem>().groupBy { it.blockStart }
            for ((_, items) in lines) {
                items.zipWithNext { a, b -> assertEquals(a.endLine, b.firstLine) }
                assertEquals(0, items.first().firstLine)
                assertEquals(items.last().layout.lineCount, items.last().endLine)
            }
        }
    }

    @Test
    fun startingAtAPageGivesTheSamePages() {
        val chapter = mixed(3)
        val typesetter = typesetter()
        val all = typesetter.pages(0, chapter).toList()
        for (anchor in listOf(all[1], all[all.size / 2], all.last())) {
            val after = typesetter.pages(0, chapter, from = anchor.start).toList()
            val before = typesetter.pages(0, chapter, until = anchor.start).toList()
            assertEquals(all.breaks(), before.breaks() + after.breaks())
        }
    }

    @Test
    fun startingAnywhereLosesNothing() {
        val chapter = mixed(5)
        val typesetter = typesetter()
        val random = Random(1)
        repeat(25) {
            val offset = random.nextInt(chapter.length.toInt())
            val after = typesetter.pages(0, chapter, from = offset).toList()
            assertTrue(after.first().items.isNotEmpty())
            if (offset > 0) {
                val before = typesetter.pages(0, chapter, until = offset).toList()
                if (before.isNotEmpty()) check(before, 0, offset)
            }
        }
    }

    @Test
    fun headingsStayWithTheirText() {
        for (lines in 1..40) {
            val chapter = chapter(
                BlockKind.Preformatted to List(lines) { "x" }.joinToString("\n"),
                BlockKind.Heading(2u) to "Title",
                BlockKind.Paragraph to words(Random(1), 200),
            )
            for (page in typesetter().pages(0, chapter)) {
                val last = page.items.last()
                assertTrue("heading stranded after $lines lines", last !is TextItem || !last.isHeading)
            }
        }
    }

    @Test
    fun placesConvertBothWays() {
        val chapter = mixed(2)
        for (page in typesetter(format.copy(continuous = true)).pages(0, chapter)) {
            for (item in page.items.filterIsInstance<TextItem>()) {
                for (line in item.firstLine until item.endLine) {
                    val offset = item.blockStart + item.layout.getLineStart(line)
                    assertEquals(offset, page.offsetAt(page.yOf(offset)))
                }
            }
        }
    }

    @Test
    fun bookStyleIsOptional() {
        val centered = plain.copy(align = Align.CENTER, top = 3f)
        val chapter = chapter(BlockKind.Paragraph to "One", BlockKind.Paragraph to "Two", style = centered)
        fun lefts(style: Boolean) = typesetter(format.copy(bookStyle = style)).pages(0, chapter).single().items
            .filterIsInstance<TextItem>().map { it.layout.getLineLeft(0) }
        assertTrue(lefts(true).all { it > 300 })
        assertTrue(lefts(false).all { it < 100 })
    }

    @Test
    fun emptyAndHugeText() {
        assertEquals(0, typesetter().pages(0, chapter()).count())
        val tiny = format.copy(width = 60, height = 20)
        val chapter = chapter(BlockKind.Paragraph to words(Random(1), 40), BlockKind.Heading(1u) to "A title")
        val pages = typesetter(tiny).pages(0, chapter).toList()
        assertEquals(chapter.length.toInt() + 1, pages.last().end)
    }
}
