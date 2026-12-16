package com.ryuk.recto.ui

import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.ryuk.recto.core.Book
import com.ryuk.recto.core.Hit
import com.ryuk.recto.core.Mentions
import com.ryuk.recto.core.ShelfBook
import com.ryuk.recto.core.isSearchable
import com.ryuk.recto.data.BookHits
import com.ryuk.recto.data.Library
import com.ryuk.recto.data.Search
import com.ryuk.recto.layout.Stretch
import java.text.Normalizer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.take
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

val Hit.place get() = Place(chapter.toInt(), start.toInt())

private fun millisSince(start: Long) = (System.nanoTime() - start) / 1_000_000

/** Waits for a pause in typing. */
private const val TYPING = 140L

/** Search inside the open book. */
class BookFinder(private val book: Book, private val search: Search, private val reader: OpenBook, private val scope: CoroutineScope) {
    var query by mutableStateOf("")
        private set
    var hits by mutableStateOf(emptyList<Hit>())
        private set

    /** There are more places than [hits] lists. */
    var isCut by mutableStateOf(false)
        private set
    var isSearching by mutableStateOf(false)
        private set

    /** Nothing was found, as opposed to not yet. */
    val isFruitless get() = !isSearching && hits.isEmpty() && isSearchable(query)

    /** The hit on screen, as an index into [hits], or -1. */
    var current by mutableIntStateOf(-1)
        private set
    private var job: Job? = null

    /** Where [name] was met before [before], to say who or what it is without giving anything away. */
    suspend fun mentions(name: String, before: Place): Mentions = withContext(Dispatchers.IO) {
        book.mentions(name, before.chapter.toUInt(), before.offset.toUInt(), RECENT_MENTIONS.toUInt())
    }

    /** [goal] is a hit to select once it is found, without moving there. */
    fun look(text: String, goal: Place? = null) {
        if (text == query && goal == null) return
        query = text
        job?.cancel()
        current = -1
        isSearching = isSearchable(text)
        if (!isSearching) {
            hits = emptyList()
            isCut = false
            return
        }
        job = scope.launch {
            if (goal == null) delay(TYPING)
            // Results of the previous query stay until there are new ones.
            var isFirst = true
            val started = System.nanoTime()
            search.inBook(book, reader.info.chapterWeights.size, text).collect { part ->
                if (part.hits.isNotEmpty() || part.isLast) {
                    if (isFirst) Log.i("RectoPerf", "first places in the book after ${millisSince(started)} ms")
                    hits = if (isFirst) part.hits else hits + part.hits
                    isFirst = false
                }
                if (goal != null && current < 0) current = hits.indexOfFirst { it.place == goal }
                if (part.isLast) {
                    isSearching = false
                    isCut = part.isCut
                    Log.i("RectoPerf", "${hits.size} places in the book after ${millisSince(started)} ms")
                }
            }
        }
    }

    fun goTo(index: Int) {
        val hit = hits.getOrNull(index) ?: return
        current = index
        reader.goTo(hit.place)
    }

    fun clear() = look("")

    fun close() {
        job?.cancel()
    }

    fun on(page: Stretch): List<Hit> = if (current < 0) emptyList() else {
        hits.filter { it.chapter.toInt() == page.chapter && it.start.toInt() < page.end && it.end.toInt() > page.start }
    }
}

/** Search on the shelf: titles and authors first, then the text of every book. */
class LibraryFinder(private val library: Library, private val search: Search, private val scope: CoroutineScope) {
    var query by mutableStateOf("")
        private set
    var books by mutableStateOf(emptyList<ShelfBook>())
        private set
    var texts by mutableStateOf(emptyList<BookHits>())
        private set
    var isSearching by mutableStateOf(false)
        private set
    val isFruitless get() = !isSearching && books.isEmpty() && texts.isEmpty() && query.isNotBlank()
    private var job: Job? = null
    var hasMore by mutableStateOf(false)
        private set

    /** A common word is in every book, so this many are enough until asked for more. */
    private var room = STEP

    fun look(text: String) {
        if (text == query) return
        query = text
        room = STEP
        run(waits = true)
    }

    fun more() {
        room += STEP
        run(waits = false)
    }

    private fun run(waits: Boolean) {
        job?.cancel()
        hasMore = false
        val text = query
        if (text.isBlank()) {
            books = emptyList()
            texts = emptyList()
            isSearching = false
            return
        }
        isSearching = true
        job = scope.launch {
            if (waits) delay(TYPING)
            val shelf = library.books.orEmpty()
            books = withContext(Dispatchers.Default) {
                val words = plain(text).split(' ').filter { it.isNotEmpty() }
                shelf.filter { book -> plain("${book.title} ${book.author} ${book.series}").let { name -> words.all { it in name } } }.take(30)
            }
            // More of the same query keeps what is there; a new one replaces it.
            val found = ArrayList<BookHits>()
            val started = System.nanoTime()
            if (!isSearchable(text)) {
                texts = emptyList()
            } else {
                search.inLibrary(text).take(room).collect { hits ->
                    if (found.isEmpty()) Log.i("RectoPerf", "first book found after ${millisSince(started)} ms")
                    found += hits
                    if (found.size >= texts.size || waits) texts = found.toList()
                }
                texts = found.toList()
                hasMore = found.size >= room
                Log.i("RectoPerf", "${found.size} books found after ${millisSince(started)} ms")
            }
            isSearching = false
        }
    }

    private fun plain(text: String) = Normalizer.normalize(text, Normalizer.Form.NFKD).replace(ACCENTS, "").lowercase()

    private companion object {
        const val STEP = 25
        val ACCENTS = Regex("\\p{Mn}+")
    }
}
