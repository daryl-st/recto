package com.ryuk.recto.data

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.ryuk.recto.core.BookException
import com.ryuk.recto.core.Foreign
import com.ryuk.recto.core.SidecarFile
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.util.TimeZone
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext

/**
 * Brings reading places, highlights, notes and bookmarks over from other
 * reading apps: from the folders KOReader keeps next to each book, and from
 * the backups of ReadEra and Moon+ Reader. Doing it again adds nothing twice.
 */
class Migration(private val context: Context, private val library: Library, private val files: BookFiles) {
    /** What is going on while it runs, or null. */
    var status by mutableStateOf<String?>(null)
        private set

    val isRunning get() = status != null

    enum class App(val label: String) { KOReader("KOReader"), ReadEra("ReadEra"), Moon("Moon+ Reader") }

    /** What came of it, said for people. */
    class Outcome(val text: String, val foundNothing: Boolean = false)

    /** KOReader's folders in [tree], or in the library's own folders if it is null. */
    suspend fun fromKOReader(tree: Uri?): Outcome = run(App.KOReader) {
        val trees = if (tree != null) listOf(tree) else library.folders.map { Uri.parse(it.uri) }
        val found = withContext(Dispatchers.IO) { trees.flatMap { runCatching { sidecars(it) }.getOrDefault(emptyList()) } }
        if (found.isEmpty()) return@run null
        val offset = TimeZone.getDefault().getOffset(System.currentTimeMillis()).toLong()
        Foreign.koreader(found, offset)
    }

    suspend fun fromBackup(app: App, uri: Uri): Outcome = run(app) {
        withContext(Dispatchers.IO) {
            val file = context.contentResolver.openFileDescriptor(uri, "r") ?: throw FileNotFoundException()
            when (app) {
                App.ReadEra -> Foreign.readera(file.detachFd())
                else -> {
                    val scratch = File(context.cacheDir, "moon-backup.db")
                    Foreign.moon(file.detachFd(), scratch.path)
                }
            }
        }
    }

    private suspend fun run(app: App, read: suspend () -> Foreign?): Outcome {
        status = "Reading what ${app.label} left…"
        return try {
            val foreign = read() ?: return Outcome(nothing(app), foundNothing = true)
            foreign.use { bring(app, it) }
        } catch (e: BookException) {
            Log.w("Recto", "could not import", e)
            when (e) {
                is BookException.Malformed, is BookException.Unsupported -> Outcome("This file isn't a ${app.label} backup.")
                else -> Outcome("Recto can't save to your library. Your phone may be out of space.")
            }
        } catch (e: Exception) {
            if (e !is IOException && e !is SecurityException && e !is IllegalArgumentException) throw e
            Log.w("Recto", "could not import", e)
            Outcome("Recto can't read that file.")
        } finally {
            status = null
        }
    }

    private fun nothing(app: App) = when (app) {
        App.KOReader -> "KOReader's notes aren't in these folders."
        else -> "There is nothing in this backup to bring over."
    }

    private suspend fun bring(app: App, foreign: Foreign): Outcome {
        var books = 0
        var marks = 0u
        var places = 0
        var missed = 0u
        val absent = mutableListOf<String>()
        val count = foreign.count().toInt()
        for (i in 0 until count) {
            if (!foreign.hasAnything(i.toUInt())) continue
            status = "Bringing over book ${i + 1} of $count…"
            val id = library.use { it.findForeign(foreign, i.toUInt()) }
            if (id == null) {
                absent += foreign.title(i.toUInt())
                continue
            }
            val uri = library.use { it.files(id) }.firstOrNull()?.let(Uri::parse) ?: continue
            val book = try {
                withContext(Dispatchers.IO) { files.open(uri, id).first }
            } catch (e: Exception) {
                if (e !is IOException && e !is SecurityException && e !is BookException) throw e
                absent += foreign.title(i.toUInt())
                continue
            }
            val imported = book.use {
                withContext(Dispatchers.Default) {
                    ensureActive()
                    foreign.place(i.toUInt(), book)
                }.use { placement -> library.use { it.import(id, placement) } }
            }
            books++
            marks += imported.annotations
            missed += imported.missed
            if (imported.moved) places++
        }
        library.refresh()
        if (books == 0 && absent.isEmpty()) return Outcome(nothing(app), foundNothing = true)
        val parts = mutableListOf<String>()
        if (books > 0) {
            val what = listOfNotNull(
                count(marks.toInt(), "highlight, note or bookmark", "highlights, notes and bookmarks").takeIf { marks > 0u },
                count(places, "reading place", "reading places").takeIf { places > 0 },
            ).ifEmpty { listOf("nothing new") }
            parts += "From ${count(books, "book", "books")}: ${what.joinToString(" and ")}."
        }
        if (missed > 0u) parts += "${count(missed.toInt(), "highlight", "highlights")} couldn't be found in the text."
        if (absent.isNotEmpty()) {
            val names = absent.take(3).joinToString(", ") + if (absent.size > 3) " and ${absent.size - 3} more" else ""
            parts += "Not in your library yet: $names. Add their folder, then do this again."
        }
        return Outcome(parts.joinToString(" "))
    }

    private fun count(n: Int, one: String, many: String) = if (n == 1) "1 $one" else "$n $many"

    /** Every `metadata.*.lua` in a folder named `*.sdr`, anywhere in [tree]. */
    private fun sidecars(tree: Uri): List<SidecarFile> {
        val found = mutableListOf<SidecarFile>()
        val waiting = ArrayDeque(listOf(DocumentsContract.getTreeDocumentId(tree) to false))
        var folders = 0
        while (waiting.isNotEmpty() && folders++ < MAX_FOLDERS) {
            val (id, isSidecar) = waiting.removeFirst()
            for (child in children(tree, id)) {
                when {
                    child.isFolder -> if (!child.name.startsWith('.') || child.name.endsWith(".sdr")) {
                        waiting += child.id to child.name.endsWith(".sdr")
                    }
                    isSidecar && child.name.startsWith("metadata.") && child.name.endsWith(".lua") && child.size in 1..MAX_SIDECAR -> {
                        val uri = DocumentsContract.buildDocumentUriUsingTree(tree, child.id)
                        val text = runCatching {
                            context.contentResolver.openInputStream(uri)?.use { it.readAtMost(MAX_SIDECAR.toInt()) }?.decodeToString()
                        }.getOrNull()
                        if (text != null) found += SidecarFile(text, child.modified)
                    }
                }
            }
        }
        return found
    }

    private class Child(val id: String, val name: String, val isFolder: Boolean, val size: Long, val modified: Long)

    private fun children(tree: Uri, id: String): List<Child> {
        val uri = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
        val columns = arrayOf(
            Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE, Document.COLUMN_SIZE,
            Document.COLUMN_LAST_MODIFIED,
        )
        val cursor = try {
            context.contentResolver.query(uri, columns, null, null, null)
        } catch (e: RuntimeException) {
            throw IOException(e)
        } ?: return emptyList()
        return cursor.use {
            List(it.count) { row ->
                it.moveToPosition(row)
                Child(it.getString(0), it.getString(1).orEmpty(), it.getString(2) == Document.MIME_TYPE_DIR, it.getLong(3), it.getLong(4))
            }
        }
    }

    private companion object {
        const val MAX_FOLDERS = 50_000
        const val MAX_SIDECAR = 16L * 1024 * 1024
    }
}
