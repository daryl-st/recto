package io.github.daryl_st.recto.data

import android.content.Context
import android.net.Uri
import android.util.AtomicFile
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** A place in a book that survives any change of layout. Offsets are UTF-16. */
data class Position(
    val chapter: Int = 0,
    val offset: Int = 0,
    /** Text at the position, to find it again if the normalizer changes. */
    val quote: String = "",
    val normalizer: Int = 0,
)

data class BookEntry(
    val id: String,
    val uri: Uri,
    val title: String,
    val author: String,
    val position: Position = Position(),
    val progress: Float = 0f,
    val openedAt: Long = 0,
)

/**
 * Books opened so far, most recent first. A small JSON file is enough for the
 * prototype; the core's database replaces it when the library stage starts.
 */
class Library(context: Context, scope: CoroutineScope) {
    private val file = AtomicFile(File(context.filesDir, "library.json"))
    private val covers = File(context.filesDir, "covers").apply { mkdirs() }
    private val writes = Channel<List<BookEntry>>(Channel.CONFLATED)

    var books by mutableStateOf(read())
        private set

    init {
        scope.launch(Dispatchers.IO) { for (snapshot in writes) write(snapshot) }
    }

    fun find(id: String) = books.firstOrNull { it.id == id }

    fun coverFile(id: String) = File(covers, "$id.jpg")

    fun put(entry: BookEntry) {
        books = (books.filter { it.id != entry.id } + entry).sortedByDescending { it.openedAt }
        writes.trySend(books)
    }

    private fun read(): List<BookEntry> = runCatching {
        val array = JSONArray(String(file.readFully()))
        List(array.length()) { i ->
            val o = array.getJSONObject(i)
            BookEntry(
                id = o.getString("id"),
                uri = Uri.parse(o.getString("uri")),
                title = o.getString("title"),
                author = o.getString("author"),
                position = Position(
                    o.getInt("chapter"), o.getInt("offset"), o.getString("quote"), o.getInt("normalizer"),
                ),
                progress = o.getDouble("progress").toFloat(),
                openedAt = o.getLong("openedAt"),
            )
        }
    }.getOrDefault(emptyList())

    private fun write(books: List<BookEntry>) {
        val array = JSONArray()
        for (b in books) {
            array.put(
                JSONObject()
                    .put("id", b.id).put("uri", b.uri.toString())
                    .put("title", b.title).put("author", b.author)
                    .put("chapter", b.position.chapter).put("offset", b.position.offset)
                    .put("quote", b.position.quote).put("normalizer", b.position.normalizer)
                    .put("progress", b.progress.toDouble()).put("openedAt", b.openedAt),
            )
        }
        val stream = file.startWrite()
        try {
            stream.write(array.toString().toByteArray())
            file.finishWrite(stream)
        } catch (_: java.io.IOException) {
            file.failWrite(stream)
        }
    }
}
