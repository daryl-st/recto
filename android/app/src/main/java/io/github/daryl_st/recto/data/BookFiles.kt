package io.github.daryl_st.recto.data

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import io.github.daryl_st.recto.core.Book
import java.io.FileNotFoundException
import java.io.IOException

/** Opens books wherever they are. */
class BookFiles(private val context: Context, private val library: Library) {
    /** A book on the shelf may have copies; any of them will do. Call from a background thread. */
    suspend fun open(uri: Uri, id: Long): Pair<Book, Uri> = try {
        read(uri) to uri
    } catch (e: Exception) {
        if (e !is IOException && e !is SecurityException) throw e
        val others = if (id == 0L) emptyList() else library.use { it.files(id) }.map(Uri::parse) - uri
        others.firstNotNullOfOrNull { other -> runCatching { read(other) }.getOrNull()?.let { it to other } } ?: throw e
    }

    private fun read(uri: Uri): Book {
        val resolver = context.contentResolver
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
}
