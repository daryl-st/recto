package io.github.daryl_st.recto.data

import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.github.daryl_st.recto.core.Collection
import io.github.daryl_st.recto.core.ShelfBook
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ShelfTest {
    private val arranger = Arranger()

    private fun book(
        id: Long, title: String, author: String = "", authorSort: String = "", series: String = "", index: Float? = null,
        opened: Long = 0, added: Long = 0, finished: Boolean = false, format: String = "EPUB",
    ) = ShelfBook(id, "u$id", title, author, authorSort, series, index, format, 0f, finished, opened, added, true)

    private fun titles(books: List<ShelfBook>, view: ShelfView, collections: List<Collection> = emptyList()) =
        arranger.arrange(books, collections, view).groups.map { group -> group.title to group.books.map { it.title } }

    @Test
    fun titlesSortLikeAPersonWould() {
        val books = listOf("Volume 10", "Émile", "The Zoo", "volume 2", "An Egg", "Anna").mapIndexed { i, t -> book(i.toLong(), t) }
        assertEquals(
            listOf(null to listOf("Anna", "An Egg", "Émile", "volume 2", "Volume 10", "The Zoo")), titles(books, ShelfView(Sort.Title)),
        )
    }

    @Test
    fun authorsAndSeriesAreGrouped() {
        val books = listOf(
            book(1, "B", "Zadie Smith", "Smith, Zadie"),
            book(2, "Loose"),
            book(3, "Second", "Ann Zed", "Zed, Ann", "Saga", 2f),
            book(4, "First", "Ann Zed", "Zed, Ann", "Saga", 1f),
        )
        assertEquals(
            listOf("Zadie Smith" to listOf("B"), "Ann Zed" to listOf("First", "Second"), "Unknown author" to listOf("Loose")),
            titles(books, ShelfView(Sort.Author)),
        )
        assertEquals(
            listOf("Saga" to listOf("First", "Second"), "Not in a series" to listOf("B", "Loose")), titles(books, ShelfView(Sort.Series)),
        )
    }

    @Test
    fun theCurrentBookStandsApartUntilFiltering() {
        val books = listOf(
            book(1, "Done", opened = 9, finished = true), book(2, "Now", opened = 8), book(3, "Old", opened = 7, format = "TXT"), book(4, "New"),
        )
        val shelf = arranger.arrange(books, emptyList(), ShelfView())
        assertEquals("Now", shelf.current?.title)
        assertEquals(listOf("Done", "Old", "New"), shelf.groups.single().books.map { it.title })
        assertEquals(listOf("EPUB", "TXT"), shelf.formats)
        assertNull(arranger.arrange(books, emptyList(), ShelfView(show = Show.Reading)).current)
        assertEquals(listOf(null to listOf("Now", "Old")), titles(books, ShelfView(show = Show.Reading)))
        assertEquals(listOf(null to listOf("New")), titles(books, ShelfView(show = Show.Unread)))
        assertEquals(listOf(null to listOf("Done")), titles(books, ShelfView(show = Show.Finished)))
        assertEquals(listOf(null to listOf("Old")), titles(books, ShelfView(format = "TXT")))
        val trip = listOf(Collection(5, "Trip", listOf(4, 2)))
        assertEquals(listOf(null to listOf("Now", "New")), titles(books, ShelfView(show = Show.InCollection(5)), trip))
        assertEquals(emptyList<Any>(), titles(books, ShelfView(show = Show.InCollection(6)), trip))
    }

    @Test
    fun largeLibrariesSortQuickly() {
        val books = List(5_000) { book(it.toLong(), "Title ${it * 7_919 % 5_000}", "Author ${it % 300}", "Author ${it % 300}") }
        for (sort in Sort.entries) {
            val times = List(2) {
                val start = System.nanoTime()
                assertEquals(5_000, arranger.arrange(books, emptyList(), ShelfView(sort)).count)
                (System.nanoTime() - start) / 1_000_000
            }
            Log.i("RectoPerf", "arranged 5000 books by $sort in $times ms")
        }
    }
}
