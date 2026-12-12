package io.github.daryl_st.recto.ui

import android.app.Application
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.provider.OpenableColumns
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.daryl_st.recto.core.Book
import io.github.daryl_st.recto.core.BookException
import io.github.daryl_st.recto.core.BookInfo
import io.github.daryl_st.recto.core.StoredBook
import io.github.daryl_st.recto.core.normalizerVersion
import io.github.daryl_st.recto.data.Library
import io.github.daryl_st.recto.data.Settings
import io.github.daryl_st.recto.layout.PageFormat
import java.io.FileNotFoundException
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class AppModel(application: Application) : AndroidViewModel(application) {
    val library = Library(application, viewModelScope)
    val settings = Settings(application)

    /** True from the tap on, before the file has been read. */
    var isReading by mutableStateOf(false)
        private set

    /** The book on screen, or 0 while it is not known yet. */
    var openId by mutableLongStateOf(0)
        private set
    var reader by mutableStateOf<Reader?>(null)
        private set
    var message by mutableStateOf<String?>(null)

    val covers = mutableStateMapOf<Long, Bitmap>()

    private var format: PageFormat? = null
    private var opening: Job? = null

    fun updateFormat(value: PageFormat) {
        format = value
        reader?.let { it.setFormat(value.inLanguageOf(it.info)) }
    }

    suspend fun loadCover(id: Long) {
        if (id in covers) return
        val file = library.coverFile(id)
        withContext(Dispatchers.IO) { if (file.exists()) BitmapFactory.decodeFile(file.path) else null }
            ?.let { covers[id] = it }
    }

    fun open(book: StoredBook) = open(Uri.parse(book.uri), book.id)

    fun open(uri: Uri, id: Long = 0) {
        val started = System.nanoTime()
        // Books sent by other apps may be readable only once; still open them.
        val lasting = runCatching {
            getApplication<Application>().contentResolver
                .takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }.isSuccess
        close()
        isReading = true
        openId = id
        opening = viewModelScope.launch {
            var book: Book? = null
            try {
                val info = withContext(Dispatchers.IO) { read(uri).also { book = it }.info() }
                val opened = book ?: return@launch
                val entry = library.recordOpen(opened, info.authors.joinToString(", "), if (lasting) uri.toString() else "")
                openId = entry.id
                reader = Reader(opened, info, entry.position, normalizerVersion(), viewModelScope, started) { position, progress ->
                    library.savePosition(entry.id, position, progress)
                }.also { reader -> format?.let { reader.setFormat(it.inLanguageOf(info)) } }
                book = null
                if (lasting && !library.coverFile(entry.id).exists()) saveCover(entry.id, opened, info)
            } catch (e: BookException) {
                fail(e)
            } catch (e: java.io.IOException) {
                fail(e)
            } catch (e: SecurityException) {
                fail(e)
            } finally {
                // Opened, but left before it could be shown.
                book?.destroy()
            }
        }
    }

    fun close() {
        opening?.cancel()
        reader?.close()
        reader = null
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

    private fun read(uri: Uri): Book {
        val resolver = getApplication<Application>().contentResolver
        val name = runCatching {
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                ?.use { if (it.moveToFirst()) it.getString(0) else null }
        }.getOrNull()
        val file = resolver.openFileDescriptor(uri, "r") ?: throw FileNotFoundException()
        return Book.open(file.detachFd(), name ?: "Untitled")
    }

    private suspend fun saveCover(id: Long, book: Book, info: BookInfo) {
        val path = info.cover ?: return
        val bitmap = withContext(Dispatchers.IO) {
            runCatching {
                decodeBitmap(book.resource(path), COVER_WIDTH)?.also { cover ->
                    library.coverFile(id).outputStream().use { cover.compress(Bitmap.CompressFormat.JPEG, 88, it) }
                }
            }.getOrNull()
        }
        if (bitmap != null) covers[id] = bitmap
    }

    /** Hyphenation follows the book's language, not the phone's. */
    private fun PageFormat.inLanguageOf(info: BookInfo): PageFormat {
        val language = info.language?.let(Locale::forLanguageTag)?.takeIf { it.language.isNotEmpty() }
        return if (language == null) this else copy(locale = language)
    }

    private companion object {
        const val COVER_WIDTH = 480
    }
}
