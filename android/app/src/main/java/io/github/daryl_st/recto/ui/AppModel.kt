package io.github.daryl_st.recto.ui

import android.app.Application
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.provider.OpenableColumns
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.daryl_st.recto.core.Book
import io.github.daryl_st.recto.core.BookException
import io.github.daryl_st.recto.core.BookInfo
import io.github.daryl_st.recto.data.BookEntry
import io.github.daryl_st.recto.data.Library
import io.github.daryl_st.recto.data.Settings
import java.security.MessageDigest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class AppModel(application: Application) : AndroidViewModel(application) {
    val library = Library(application, viewModelScope)
    val settings = Settings(application)

    /** The book on screen. Set on tap, before the file has been read. */
    var openId by mutableStateOf<String?>(null)
        private set
    var reader by mutableStateOf<Reader?>(null)
        private set
    var message by mutableStateOf<String?>(null)

    val covers = mutableStateMapOf<String, Bitmap>()

    private var viewport: Viewport? = null
    private var opening: Job? = null

    fun updateViewport(value: Viewport) {
        viewport = value
        reader?.setViewport(value)
    }

    suspend fun loadCover(id: String) {
        if (id in covers) return
        val file = library.coverFile(id)
        withContext(Dispatchers.IO) { if (file.exists()) BitmapFactory.decodeFile(file.path) else null }
            ?.let { covers[id] = it }
    }

    fun open(uri: Uri) {
        val started = System.nanoTime()
        val resolver = getApplication<Application>().contentResolver
        // Books sent by other apps may be readable only once; still open them.
        val lasting = runCatching {
            resolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }.isSuccess
        val id = idOf(uri)
        close()
        openId = id
        opening = viewModelScope.launch {
            val opened = withContext(Dispatchers.IO) { runCatching { read(uri) } }
            val (book, info) = opened.getOrElse {
                openId = null
                message = when (it) {
                    is BookException.Protected -> "This book is protected by DRM, so Recto can't open it."
                    is BookException.Unsupported -> "Recto can't read this kind of file yet."
                    is BookException.Malformed -> "This book is damaged and can't be opened."
                    else -> "Recto can't reach this file. It may have been moved or deleted."
                }
                return@launch
            }
            if (openId != id) {
                book.destroy()
                return@launch
            }
            val known = library.find(id)
            val entry = BookEntry(
                id, uri, info.title, info.authors.joinToString(", "),
                openedAt = System.currentTimeMillis(),
                position = known?.position ?: io.github.daryl_st.recto.data.Position(),
                progress = known?.progress ?: 0f,
            )
            if (lasting) library.put(entry)
            reader = Reader(book, info, entry.position, viewModelScope, started) { position, progress ->
                if (lasting) library.put(entry.copy(position = position, progress = progress))
            }.also { reader -> viewport?.let(reader::setViewport) }
            if (known == null && lasting) saveCover(id, book, info)
        }
    }

    fun close() {
        opening?.cancel()
        reader?.close()
        reader = null
        openId = null
    }

    override fun onCleared() = close()

    private fun read(uri: Uri): Pair<Book, BookInfo> {
        val resolver = getApplication<Application>().contentResolver
        val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null }
        val file = resolver.openFileDescriptor(uri, "r") ?: throw java.io.FileNotFoundException()
        val book = Book.open(file.detachFd(), name ?: "Untitled")
        return book to book.info()
    }

    private suspend fun saveCover(id: String, book: Book, info: BookInfo) {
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

    private fun idOf(uri: Uri) = MessageDigest.getInstance("SHA-256").digest(uri.toString().toByteArray())
        .take(12).joinToString("") { "%02x".format(it) }

    private companion object {
        const val COVER_WIDTH = 480
    }
}
