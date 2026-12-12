package io.github.daryl_st.recto.data

import android.content.Context
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.daryl_st.recto.core.Book
import io.github.daryl_st.recto.core.BookException
import io.github.daryl_st.recto.core.Position
import io.github.daryl_st.recto.core.Store
import io.github.daryl_st.recto.core.StoredBook
import java.io.File
import java.util.concurrent.Executors
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONException

/** Books opened so far, most recent first. The database is only used on one worker. */
class Library(private val context: Context, scope: CoroutineScope) {
    private val worker = DATABASE.asCoroutineDispatcher()
    private val covers = File(context.filesDir, "covers")
    private val store by lazy(::open)

    /** Null until the database has been read. */
    var books by mutableStateOf<List<StoredBook>?>(null)
        private set

    init {
        scope.launch { refresh() }
    }

    fun coverFile(id: Long) = File(covers, "$id.jpg")

    /** [uri] is empty if the file cannot be opened again later. */
    suspend fun recordOpen(book: Book, author: String, uri: String): StoredBook {
        val entry = withContext(worker) { store.recordOpen(book, author, uri, System.currentTimeMillis()) }
        refresh()
        return entry
    }

    /** Safe to call on every page turn; runs even if the app is closing. */
    fun savePosition(id: Long, position: Position, progress: Float) {
        books = books?.map { if (it.id == id) it.copy(position = position, progress = progress) else it }
        val now = System.currentTimeMillis()
        DATABASE.execute {
            try {
                store.savePosition(id, position, progress, now)
            } catch (e: BookException) {
                Log.w("Recto", "could not save the position", e)
            }
        }
    }

    private suspend fun refresh() {
        books = withContext(worker) { runCatching { store.books() }.getOrDefault(emptyList()) }
    }

    private fun open(): Store {
        val file = File(context.filesDir, "library.db")
        covers.mkdirs()
        val store = try {
            Store.open(file.path)
        } catch (_: BookException.Storage) {
            // Keep the damaged database for rescue and start a new one, so
            // the app can still open books.
            for (suffix in listOf("", "-wal", "-shm")) {
                File(file.path + suffix).takeIf(File::exists)?.renameTo(File(file.path + suffix + ".damaged"))
            }
            Store.open(file.path)
        }
        importPrototype(store)
        return store
    }

    /** The prototype kept its library in a JSON file. */
    private fun importPrototype(store: Store) {
        val file = File(context.filesDir, "library.json")
        if (!file.exists()) return
        try {
            val array = JSONArray(file.readText())
            for (i in 0 until array.length()) {
                val o = array.getJSONObject(i)
                val id = store.importBook(
                    StoredBook(
                        0, o.getString("uri"), o.getString("title"), o.getString("author"),
                        Position(
                            o.getInt("chapter").toUInt(), o.getInt("offset").toUInt(),
                            o.getString("quote"), o.getInt("normalizer").toUInt(),
                        ),
                        o.getDouble("progress").toFloat(), o.getLong("openedAt"),
                    ),
                )
                File(covers, "${o.getString("id")}.jpg").renameTo(coverFile(id))
            }
        } catch (e: JSONException) {
            Log.w("Recto", "could not import the old library", e)
        }
        file.renameTo(File(context.filesDir, "library.json.imported"))
    }

    private companion object {
        val DATABASE = Executors.newSingleThreadExecutor { Thread(it, "recto-db") }
    }
}
