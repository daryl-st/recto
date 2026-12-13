package io.github.daryl_st.recto.ui

import android.app.Application
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.daryl_st.recto.core.Book
import io.github.daryl_st.recto.core.BookException
import io.github.daryl_st.recto.core.BookInfo
import io.github.daryl_st.recto.core.ShelfBook
import io.github.daryl_st.recto.core.normalizerVersion
import io.github.daryl_st.recto.data.Arranger
import io.github.daryl_st.recto.data.Covers
import io.github.daryl_st.recto.data.Library
import io.github.daryl_st.recto.data.Scanner
import io.github.daryl_st.recto.data.Settings
import io.github.daryl_st.recto.data.Shelf
import io.github.daryl_st.recto.data.ShelfView
import io.github.daryl_st.recto.layout.PageFormat
import java.io.FileNotFoundException
import java.io.IOException
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class AppModel(application: Application) : AndroidViewModel(application) {
    val library = Library(application, viewModelScope)
    val settings = Settings(application)
    val covers = Covers(application)
    val scanner = Scanner(application, library, covers, viewModelScope)
    private val arranger = Arranger()

    /** Filters start over each time; the order is remembered. */
    var view by mutableStateOf(ShelfView(settings.sort))
        private set

    /** Null until the library has been read. */
    var shelf by mutableStateOf<Shelf?>(null)
        private set

    /** True from the tap on, before the file has been read. */
    var isReading by mutableStateOf(false)
        private set

    /** The book on screen, or 0 while it is not known yet. */
    var openId by mutableLongStateOf(0)
        private set
    var reader by mutableStateOf<Reader?>(null)
        private set
    var message by mutableStateOf<String?>(null)

    private var format: PageFormat? = null
    private var opening: Job? = null

    init {
        viewModelScope.launch {
            snapshotFlow { Triple(library.books, library.collections, view) }.collectLatest { (books, collections, view) ->
                shelf = withContext(Dispatchers.Default) { arranger.arrange(books ?: return@withContext null, collections, view) }
            }
        }
        viewModelScope.launch {
            // Starting up comes first.
            snapshotFlow { shelf }.first { it != null }
            delay(400)
            scanner.scanIfStale()
        }
    }

    fun show(value: ShelfView) {
        if (value.sort != view.sort) settings.choose(value.sort)
        view = value
    }

    fun onReturn() {
        if (shelf != null) scanner.scanIfStale()
    }

    /** Takes a book that was picked by hand off the shelf. */
    fun forget(book: ShelfBook) = library.change { store ->
        store.forget(book.id).forEach(scanner::release)
    }

    fun updateFormat(value: PageFormat) {
        format = value
        reader?.let { it.setFormat(value.inLanguageOf(it.info)) }
    }

    fun open(book: ShelfBook) = open(Uri.parse(book.uri), book.id)

    fun open(uri: Uri, id: Long = 0) {
        val started = System.nanoTime()
        // Books sent by other apps may be readable only once; still open them.
        val lasting = id != 0L || runCatching {
            getApplication<Application>().contentResolver
                .takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }.isSuccess
        close()
        isReading = true
        openId = id
        scanner.paused.value = true
        opening = viewModelScope.launch {
            var book: Book? = null
            try {
                var address = uri
                val info = withContext(Dispatchers.IO) {
                    val (found, at) = readAnywhere(uri, id)
                    book = found
                    address = at
                    found.info()
                }
                val opened = book ?: return@launch
                val entry = library.recordOpen(opened, if (lasting) address.toString() else "")
                openId = entry.id
                reader = Reader(opened, info, entry.position, normalizerVersion(), viewModelScope, started) { position, progress ->
                    library.savePosition(entry.id, position, progress)
                }.also { reader -> format?.let { reader.setFormat(it.inLanguageOf(info)) } }
                book = null
                if (lasting && !covers.exists(entry.id)) saveCover(entry.id, opened, info)
            } catch (e: BookException) {
                fail(e)
            } catch (e: IOException) {
                fail(e)
                // The shelf is out of date, so bring it up to date.
                scanner.scan()
            } catch (e: SecurityException) {
                fail(e)
            } finally {
                // Opened, but left before it could be shown.
                book?.destroy()
                scanner.paused.value = false
            }
        }
    }

    fun close() {
        opening?.cancel()
        if (reader != null) {
            reader?.close()
            reader = null
            // The shelf must be right in its first frame, not a moment later.
            library.settle()
            library.books?.let { shelf = arranger.arrange(it, library.collections, view) }
        }
        isReading = false
    }

    override fun onCleared() = close()

    private fun fail(error: Exception) {
        isReading = false
        message = when (error) {
            is BookException.Protected -> "This book is protected by DRM, so Recto can't open it."
            is BookException.Unsupported -> "Recto can't read this kind of file yet."
            is BookException.Malformed -> "This book is damaged and can't be opened."
            is BookException.Storage -> "Recto can't save to your library. Your phone may be out of space."
            else -> "Recto can't reach this file. It may have been moved or deleted."
        }
    }

    /** A book on the shelf may have copies; any of them will do. */
    private suspend fun readAnywhere(uri: Uri, id: Long): Pair<Book, Uri> = try {
        read(uri) to uri
    } catch (e: Exception) {
        if (e !is IOException && e !is SecurityException) throw e
        val others = if (id == 0L) emptyList() else library.use { it.files(id) }.map(Uri::parse) - uri
        others.firstNotNullOfOrNull { other -> runCatching { read(other) }.getOrNull()?.let { it to other } } ?: throw e
    }

    private fun read(uri: Uri): Book {
        val resolver = getApplication<Application>().contentResolver
        val name = runCatching {
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                ?.use { if (it.moveToFirst()) it.getString(0) else null }
        }.getOrNull()
        val file = try {
            resolver.openFileDescriptor(uri, "r")
        } catch (e: IllegalArgumentException) {
            // What Android says when a file in a library folder was deleted.
            throw IOException(e)
        } ?: throw FileNotFoundException()
        return Book.open(file.detachFd(), name ?: "Untitled")
    }

    private suspend fun saveCover(id: Long, book: Book, info: BookInfo) {
        val path = info.cover ?: return
        val saved = withContext(Dispatchers.IO) {
            runCatching { book.resource(path) }.getOrNull()?.let { covers.save(id, it) } == true
        }
        if (saved) covers.markSaved(id)
    }

    /** Hyphenation follows the book's language, not the phone's. */
    private fun PageFormat.inLanguageOf(info: BookInfo): PageFormat {
        val language = info.language?.let(Locale::forLanguageTag)?.takeIf { it.language.isNotEmpty() }
        return if (language == null) this else copy(locale = language)
    }
}
