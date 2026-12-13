package io.github.daryl_st.recto.data

import android.content.Context
import android.net.Uri
import android.os.Process
import android.util.Log
import io.github.daryl_st.recto.core.Book
import io.github.daryl_st.recto.core.BookException
import io.github.daryl_st.recto.core.Hit
import io.github.daryl_st.recto.core.KnownBook
import io.github.daryl_st.recto.core.SearchIndex
import io.github.daryl_st.recto.core.ShelfBook
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** What was found in one book. */
data class BookHits(val book: ShelfBook, val hits: List<Hit>, val count: Int)

/**
 * Finds words in books. An index of which chapters contain which words is
 * filled in the background and narrows the search down; books that are not in
 * it yet are read in full instead, so nothing has to wait for it.
 */
class Search(
    private val context: Context,
    private val library: Library,
    private val files: BookFiles,
    private val paused: MutableStateFlow<Boolean>,
    private val scope: CoroutineScope,
) {
    private val worker = INDEXER.asCoroutineDispatcher()
    private val index by lazy(::open)
    private var job: Job? = null
    private var again = false

    /** Not worth another try before the next launch. */
    private val unreadable = HashSet<String>()

    /** Adds new books to the index, the ones read last first. */
    fun catchUp() {
        if (job?.isActive == true) {
            again = true
            return
        }
        job = scope.launch {
            do {
                again = false
                try {
                    withContext(worker) { fill() }
                } catch (e: BookException) {
                    // Searching still works, only slower.
                    Log.w("Recto", "stopped indexing", e)
                }
            } while (again)
        }
    }

    private suspend fun fill() {
        val started = System.nanoTime()
        val known = library.use { it.knownBooks() }
        index.keep(known.map { it.fingerprint })
        val missing = index.missing(known.map { it.fingerprint }).filter { it !in unreadable }
        if (missing.isEmpty()) return
        val ids = known.associate { it.fingerprint to it.id }
        for (fingerprint in missing) {
            paused.first { !it }
            val id = ids.getValue(fingerprint)
            val uri = library.use { it.files(id) }.firstOrNull() ?: continue
            try {
                files.open(Uri.parse(uri), id).first.use(index::add)
            } catch (e: Exception) {
                if (e !is BookException && e !is IOException && e !is SecurityException) throw e
                unreadable += fingerprint
            }
        }
        Log.i("RectoPerf", "indexed ${missing.size} books in ${(System.nanoTime() - started) / 1_000_000} ms")
    }

    /** Finds [text] in an open book, a few chapters at a time. */
    fun inBook(book: Book, chapterCount: Int, text: String): Flow<BookPart> = flow {
        val known = try {
            index.chapters(book.fingerprint(), text)
        } catch (e: BookException) {
            Log.w("Recto", "searching without the index", e)
            null
        }
        var room = LIMIT
        var step = 4
        var rest = known ?: List(chapterCount) { it.toUInt() }
        while (rest.isNotEmpty() && room > 0) {
            val found = try {
                book.find(text, rest.take(step), room.toUInt())
            } catch (e: IllegalStateException) {
                // The book was closed at this moment.
                currentCoroutineContext().ensureActive()
                throw e
            }
            rest = rest.drop(step)
            // The first results matter most; after that, larger steps.
            step = 24
            room -= found.hits.size
            emit(BookPart(found.hits, isLast = rest.isEmpty() || room <= 0, isCut = room <= 0))
        }
        if (known?.isEmpty() == true) emit(BookPart(emptyList(), isLast = true, isCut = false))
    }.flowOn(Dispatchers.IO)

    data class BookPart(val hits: List<Hit>, val isLast: Boolean, /** There is more than can be shown. */ val isCut: Boolean)

    /** Finds [text] in every book on the shelf, in shelf order. */
    fun inLibrary(text: String): Flow<BookHits> = flow {
        val shelf = library.use { store -> store.books() to store.knownBooks() }
        val books = shelf.first.associateBy { it.id }
        val known: List<KnownBook> = shelf.second
        val found = try {
            val waiting = index.missing(known.map { it.fingerprint }).toSet()
            val candidates = index.search(text).associate { it.fingerprint to it.chapters }
            known.filter { it.fingerprint in candidates }.map { it to candidates[it.fingerprint] } +
                known.filter { it.fingerprint in waiting }.map { it to null }
        } catch (e: BookException) {
            Log.w("Recto", "searching without the index", e)
            known.map { it to null }
        }
        for ((candidate, chapters) in found) {
            val book = books[candidate.id] ?: continue
            lookInto(book, chapters, text)?.let { emit(it) }
        }
    }.flowOn(Dispatchers.IO)

    private suspend fun lookInto(entry: ShelfBook, chapters: List<UInt>?, text: String): BookHits? {
        val book = try {
            files.open(Uri.parse(entry.uri), entry.id).first
        } catch (e: Exception) {
            if (e !is BookException && e !is IOException && e !is SecurityException) throw e
            return null
        }
        return book.use {
            val hits = ArrayList<Hit>()
            var count = 0
            var rest = chapters ?: List(book.info().chapterWeights.size) { it.toUInt() }
            while (rest.isNotEmpty() && count < MANY) {
                currentCoroutineContext().ensureActive()
                val found = book.find(text, rest.take(8), (SAMPLE - hits.size).toUInt())
                rest = rest.drop(8)
                hits += found.hits
                count += found.count.toInt()
            }
            if (count == 0) null else BookHits(entry, hits, count)
        }
    }



    /** Not backed up: it can be made again from the books. */
    private fun open() = SearchIndex.open(File(context.noBackupFilesDir, "search.db").path)

    companion object {
        /** Places shown per book in the library search. */
        private const val SAMPLE = 3

        /** Counting stops here. */
        const val MANY = 100

        /** Places listed when searching one book. */
        const val LIMIT = 1_000

        private val INDEXER = Executors.newSingleThreadExecutor { task ->
            Thread({
                Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND)
                task.run()
            }, "recto-index")
        }
    }
}
