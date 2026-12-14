package io.github.daryl_st.recto.layout

import io.github.daryl_st.recto.core.PageLink
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class LeafTest {
    /** Letters 10 wide and 20 high, in lines 30 apart. */
    private fun leaf(text: String, links: List<PageLink> = emptyList()): Leaf {
        val boxes = ArrayList<Float>()
        var x = 100f
        var y = 100f
        for (c in text) {
            if (c == '\n') {
                boxes += listOf(x, y, x, y + 20)
                x = 100f
                y += 30
            } else {
                boxes += listOf(x, y, x + 10, y + 20)
                x += 10
            }
        }
        return Leaf(3, 600f, 800f, text, boxes.toFloatArray(), links)
    }

    private val page = leaf("one two\nthree four")

    @Test
    fun findsWordsAndPlaces() {
        assertEquals(4..7, page.wordAt(145f, 110f, 10f))
        assertEquals(8..13, page.wordAt(105f, 140f, 10f))
        assertNull(page.wordAt(400f, 110f, 10f))
        assertNull(page.wordAt(145f, 400f, 10f))
        assertEquals(0, page.offsetNear(0f, 0f))
        assertEquals(5, page.offsetNear(148f, 110f))
        assertEquals(18, page.offsetNear(590f, 790f))
        assertEquals(4..7, page.wordAt(5))
    }

    @Test
    fun joinsLettersOfALine() {
        val areas = page.areas(4, 13)
        assertEquals(2, areas.size)
        assertEquals(listOf(140f, 100f, 170f, 120f), areas[0].run { listOf(left, top, right, bottom) })
        assertEquals(listOf(100f, 130f, 150f, 150f), areas[1].run { listOf(left, top, right, bottom) })
        assertEquals(emptyList<Any>(), page.areas(50, 60))
    }

    @Test
    fun emptyPagesHaveAPlaceForABookmark() {
        val empty = leaf("")
        assertEquals(0 to 1, empty.start to empty.end)
        assertNull(empty.wordAt(10f, 10f, 50f))
        assertNull(empty.wordAt(0))
        assertNull(empty.offsetNear(10f, 10f))
        assertFalse(empty.isRightToLeftAt(0))
    }

    @Test
    fun touchesLinks() {
        val page = leaf("a", listOf(PageLink(10f, 10f, 50f, 20f, "#page=2"), PageLink(60f, 10f, 90f, 20f, "#page=3")))
        assertEquals("#page=2", page.linkAt(30f, 15f)?.target)
        assertEquals("#page=3", page.linkAt(58f, 15f)?.target)
        assertNull(page.linkAt(300f, 300f))
    }
}
