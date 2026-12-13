package io.github.daryl_st.recto.data

import android.icu.text.Collator
import android.icu.text.RuleBasedCollator
import io.github.daryl_st.recto.core.Collection
import io.github.daryl_st.recto.core.ShelfBook
import java.util.concurrent.ConcurrentHashMap

enum class Sort(val label: String) {
    Recent("Last read"), Added("Newest"), Title("Title"), Author("Author"), Series("Series")
}

/** Which books to show. */
sealed interface Show {
    data object All : Show
    data object Reading : Show
    data object Unread : Show
    data object Finished : Show
    data class InCollection(val id: Long) : Show
}

/** [format] is null for every format. */
data class ShelfView(val sort: Sort = Sort.Recent, val show: Show = Show.All, val format: String? = null) {
    val isFiltered get() = show != Show.All || format != null
}

data class ShelfGroup(val title: String?, val books: List<ShelfBook>)

/** What the home screen shows. [current] is not repeated in [groups]. */
data class Shelf(val view: ShelfView, val current: ShelfBook?, val groups: List<ShelfGroup>, val formats: List<String>) {
    val count = groups.sumOf { it.books.size }
}

/** Orders books for the shelf. Sort keys are kept, so doing it again is fast. */
class Arranger {
    private val collator = Collator.getInstance().apply { (this as? RuleBasedCollator)?.numericCollation = true }.freeze()
    private val keys = ConcurrentHashMap<String, ByteArray>()

    /** [books] are ordered by when they were last read, then added. */
    fun arrange(books: List<ShelfBook>, collections: List<Collection>, view: ShelfView): Shelf {
        // While filtering, every match belongs in the list.
        val current = if (view.isFiltered) null else books.firstOrNull { it.openedAt > 0 && !it.finished }
        val members = (view.show as? Show.InCollection)?.let { show ->
            collections.firstOrNull { it.id == show.id }?.books.orEmpty().toHashSet()
        }
        val shown = books.filter { book ->
            book !== current && (view.format == null || book.format == view.format) && when (view.show) {
                Show.All -> true
                Show.Reading -> book.openedAt > 0 && !book.finished
                Show.Unread -> book.openedAt == 0L && !book.finished
                Show.Finished -> book.finished
                is Show.InCollection -> book.id in members.orEmpty()
            }
        }
        val groups = when (view.sort) {
            Sort.Recent -> listOf(ShelfGroup(null, shown))
            Sort.Added -> listOf(ShelfGroup(null, shown.sortedByDescending { it.addedAt }))
            Sort.Title -> listOf(ShelfGroup(null, shown.sortedWith(byTitle)))
            Sort.Author -> grouped(shown.sortedWith(byAuthor.then(byTitle)), { it.author }, "Unknown author")
            Sort.Series -> grouped(shown.sortedWith(bySeries), { it.series }, "Not in a series")
        }
        return Shelf(view, current, groups.filter { it.books.isNotEmpty() }, books.map { it.format }.filter { it.isNotEmpty() }.distinct().sorted())
    }

    /** Books without a name to group by go last. */
    private fun grouped(books: List<ShelfBook>, name: (ShelfBook) -> String, none: String): List<ShelfGroup> {
        val groups = books.groupBy(name)
        return groups.filterKeys { it.isNotEmpty() }.map { ShelfGroup(it.key, it.value) } +
            listOfNotNull(groups[""]?.let { ShelfGroup(none, it) })
    }

    // A leading article is ignored in names of every kind.
    private val byTitle = compareByKey { it.title }
    private val byAuthor = compareByKey { it.authorSort.ifEmpty { it.author } }
    private val bySeries = compareByKey { it.series }.thenBy { it.seriesIndex ?: Float.MAX_VALUE }.then(byTitle)

    private fun compareByKey(text: (ShelfBook) -> String) = Comparator<ShelfBook> { a, b -> compare(key(text(a)), key(text(b))) }

    private fun key(text: String) = keys.getOrPut(text) { collator.getCollationKey(text.replace(ARTICLE, "")).toByteArray() }

    private fun compare(a: ByteArray, b: ByteArray): Int {
        for (i in 0 until minOf(a.size, b.size)) {
            val difference = a[i].toUByte().compareTo(b[i].toUByte())
            if (difference != 0) return difference
        }
        return a.size.compareTo(b.size)
    }

    private companion object {
        val ARTICLE = Regex("^(the|an?) ", RegexOption.IGNORE_CASE)
    }
}
