package com.ryuk.recto.data

import android.content.Context
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.ryuk.recto.core.Book
import com.ryuk.recto.core.BookException
import com.ryuk.recto.core.Collection
import com.ryuk.recto.core.Folder
import com.ryuk.recto.core.Opened
import com.ryuk.recto.core.Position
import com.ryuk.recto.core.ShelfBook
import com.ryuk.recto.core.Store
import java.io.File
import java.time.LocalDate
import java.util.concurrent.Executors
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import com.ryuk.recto.core.Steady

/**
 * What is on the shelf. The database is only used on one worker; the state
 * here is a copy for the screen, read and changed on the main thread.
 */
class Library(private val context: Context, private val scope: CoroutineScope) {
    private val worker = DATABASE.asCoroutineDispatcher()
    private val store by lazy(::open)

    /** Null until the database has been read. Most recently read first. */
    var books by mutableStateOf<List<ShelfBook>?>(null)
        private set
    var folders by mutableStateOf(emptyList<Folder>())
        private set
    var collections by mutableStateOf(emptyList<Collection>())
        private set

    /** Told on the main thread when something could not be saved, as when the phone is full. */
    var onSaveFailed: () -> Unit = {}

    private fun failed(e: BookException, what: String) {
        Log.w("Recto", "could not $what", e)
        if (e is BookException.Storage) scope.launch(Dispatchers.Main) { onSaveFailed() }
    }

    /** Reading progress that [books] does not show yet. */
    private var moved: Pair<Long, Float>? = null

    init {
        scope.launch { refresh() }
    }

    /** Runs [block] on the database worker. */
    suspend fun <T> use(block: (Store) -> T): T = withContext(worker) { block(store) }

    /** Changes the database, then shows the result. */
    fun change(block: (Store) -> Unit) {
        scope.launch {
            try {
                use(block)
            } catch (e: BookException) {
                failed(e, "change the library")
            }
            refresh()
        }
    }

    suspend fun refresh() = withContext(Dispatchers.Main.immediate) {
        try {
            val (newBooks, newFolders, newCollections) = use { Triple(it.books(), it.folders(), it.collections()) }
            books = newBooks
            folders = newFolders
            collections = newCollections
        } catch (e: BookException) {
            Log.w("Recto", "could not read the library", e)
            books = books.orEmpty()
        }
    }

    /** [uri] is empty if the file cannot be opened again later. */
    suspend fun recordOpen(book: Book, uri: String): Opened {
        val opened = use { it.recordOpen(book, uri, System.currentTimeMillis()) }
        scope.launch {
            // Not while the shelf is still fading out.
            delay(500)
            refresh()
        }
        return opened
    }

    /** Safe to call on every page turn; runs even if the app is closing. */
    fun savePosition(id: Long, position: Position, progress: Float) {
        moved = id to progress
        val now = System.currentTimeMillis()
        DATABASE.execute {
            try {
                store.savePosition(id, position, progress, now)
            } catch (e: BookException) {
                failed(e, "save the position")
            }
        }
    }

    /** Safe to call for every small change. Empty if the book has no style of its own. */
    fun saveStyle(id: Long, style: String) = DATABASE.execute {
        try {
            store.setStyle(id, style)
        } catch (e: BookException) {
            Log.w("Recto", "could not save the style", e)
        }
    }

    fun addReading(id: Long, seconds: Long, steady: Steady) {
        val day = LocalDate.now().toEpochDay()
        DATABASE.execute {
            try {
                store.addReading(id, day, seconds, steady)
            } catch (e: BookException) {
                Log.w("Recto", "could not save the reading time", e)
            }
        }
    }

    /** Brings [books] up to date after reading, without waiting for the database. */
    fun settle() {
        val (id, progress) = moved ?: return
        moved = null
        val list = books ?: return
        val book = list.firstOrNull { it.id == id } ?: return
        // The same rule as in the database.
        val finished = if (progress >= 0.995f) true else if (progress < 0.05f) false else book.finished
        val read = book.copy(progress = progress, finished = finished, openedAt = System.currentTimeMillis())
        books = listOf(read) + list.filter { it.id != id }
    }

    private fun open(): Store {
        val file = File(context.filesDir, "library.db")
        return try {
            Store.open(file.path)
        } catch (_: BookException.Storage) {
            // Keep the damaged database for rescue and start a new one, so
            // the app can still open books.
            for (suffix in listOf("", "-wal", "-shm")) {
                File(file.path + suffix).takeIf(File::exists)?.renameTo(File(file.path + suffix + ".damaged"))
            }
            Store.open(file.path)
        }
    }

    private companion object {
        val DATABASE = Executors.newSingleThreadExecutor { Thread(it, "recto-db") }
    }
}
