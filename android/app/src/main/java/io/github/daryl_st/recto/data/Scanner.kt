package io.github.daryl_st.recto.data

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Process
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.daryl_st.recto.core.BookException
import io.github.daryl_st.recto.core.Folder
import io.github.daryl_st.recto.core.FoundFile
import io.github.daryl_st.recto.core.PendingFile
import io.github.daryl_st.recto.core.Scan
import java.io.FileNotFoundException
import java.io.IOException
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Keeps the library in step with its folders. Listing is quick and puts every
 * book on the shelf under its file name; titles and covers follow, newest
 * files first. Stopping at any point is safe: the rest is done next time.
 */
class Scanner(
    private val context: Context,
    private val library: Library,
    private val covers: Covers,
    private val scope: CoroutineScope,
) {
    private val worker = WORKERS.asCoroutineDispatcher()
    private var job: Job? = null
    private var again = false
    private var lastScan = 0L

    /** Called after each scan. */
    var onFinished: () -> Unit = {}

    /** Set while a book is being opened, which must not wait for this. */
    val paused = MutableStateFlow(false)

    /** What is going on, for a first scan or one with much to do. */
    var status by mutableStateOf<String?>(null)
        private set

    /** Folders that could not be read, such as one on a removed card. */
    var unreachable by mutableStateOf(emptySet<Long>())
        private set

    fun scan() {
        if (job?.isActive == true) {
            again = true
            return
        }
        job = scope.launch {
            do {
                again = false
                lastScan = System.currentTimeMillis()
                try {
                    run()
                } catch (e: BookException) {
                    Log.w("Recto", "stopped scanning", e)
                } finally {
                    status = null
                }
            } while (again)
            onFinished()
        }
    }

    /** Folders report changes unreliably, so look whenever the user returns. */
    fun scanIfStale() {
        if (System.currentTimeMillis() - lastScan > STALE) scan()
    }

    fun add(tree: Uri) {
        scope.launch {
            try {
                context.contentResolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            } catch (e: SecurityException) {
                Log.w("Recto", "no lasting access to the folder", e)
                return@launch
            }
            val name = withContext(worker) { nameOf(tree) }
            library.use { it.addFolder(tree.toString(), name) }
            library.refresh()
            scan()
        }
    }

    fun remove(folder: Folder) {
        scope.launch {
            val gone = library.use { it.removeFolder(folder.id) }
            gone.forEach(covers::delete)
            release(folder.uri)
            library.refresh()
        }
    }

    fun release(uri: String) {
        try {
            context.contentResolver.releasePersistableUriPermission(Uri.parse(uri), Intent.FLAG_GRANT_READ_URI_PERMISSION)
        } catch (_: SecurityException) {
            // It was withdrawn already.
        }
    }

    private suspend fun run() {
        val started = System.nanoTime()
        val folders = library.use { it.folders() }
        val failed = HashSet<Long>()
        for (folder in folders) {
            if (folder.scannedAt == 0L) status = "Looking for books in ${folder.name}"
            try {
                list(folder)
            } catch (e: IOException) {
                Log.w("Recto", "cannot list a folder", e)
                failed += folder.id
            }
        }
        unreachable = failed
        library.refresh()
        val pending = library.use { it.pending() }
        Log.i("RectoPerf", "listed ${folders.size} folders in ${millisSince(started)} ms, ${pending.size} files to read")
        if (pending.isNotEmpty()) {
            read(pending)
            Log.i("RectoPerf", "read ${pending.size} files in ${millisSince(started)} ms")
        }
        val gone = library.use { it.dropLost() }
        gone.forEach(covers::delete)
        library.refresh()
    }

    /** Throws [IOException] if any part cannot be listed, so nothing is dropped by mistake. */
    private suspend fun list(folder: Folder) {
        val tree = Uri.parse(folder.uri)
        val scan = System.currentTimeMillis()
        val batch = ArrayList<FoundFile>()
        var shown = folder.scannedAt != 0L
        suspend fun flush() {
            if (batch.isEmpty()) return
            val files = batch.toList()
            batch.clear()
            library.use { it.addFiles(folder.id, scan, files) }
            if (!shown) library.refresh()
            // The first screenful is enough until everything is listed.
            shown = true
        }
        withContext(worker) {
            val waiting = ArrayDeque(listOf(DocumentsContract.getTreeDocumentId(tree)))
            val visited = HashSet(waiting)
            while (waiting.isNotEmpty()) {
                ensureActive()
                for (file in children(tree, waiting.removeFirst())) {
                    if (file.isFolder) {
                        if (!file.name.startsWith('.') && visited.add(file.id)) waiting += file.id
                    } else {
                        val uri = DocumentsContract.buildDocumentUriUsingTree(tree, file.id)
                        batch += FoundFile(uri.toString(), file.name, file.size, file.modified)
                        if (batch.size >= BATCH) flush()
                    }
                }
            }
            flush()
        }
        library.use { it.finishScan(folder.id, scan) }
    }

    private class Child(val id: String, val name: String, val isFolder: Boolean, val size: Long, val modified: Long)

    private fun children(tree: Uri, id: String): List<Child> {
        val uri = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
        val cursor = try {
            context.contentResolver.query(uri, COLUMNS, null, null, null)
        } catch (e: RuntimeException) {
            // Providers throw all sorts of things when access was withdrawn.
            throw IOException(e)
        }
        return cursor?.use {
            List(it.count) { row ->
                it.moveToPosition(row)
                Child(it.getString(0), it.getString(1).orEmpty(), it.getString(2) == Document.MIME_TYPE_DIR, it.getLong(3), it.getLong(4))
            }
        } ?: throw FileNotFoundException(uri.toString())
    }

    private suspend fun read(files: List<PendingFile>) = coroutineScope {
        val next = AtomicInteger()
        val showStatus = files.size > 20
        val refresher = launch {
            while (true) {
                if (showStatus) status = "Reading titles and covers, ${next.get().coerceAtMost(files.size)} of ${files.size}"
                delay(1_500)
                library.refresh()
            }
        }
        coroutineScope {
            repeat(THREADS) {
                launch(worker) {
                    while (true) {
                        paused.first { !it }
                        val file = files.getOrNull(next.getAndIncrement()) ?: break
                        read(file)
                    }
                }
            }
        }
        refresher.cancel()
    }

    private suspend fun read(file: PendingFile) {
        val scan = try {
            val uri = Uri.parse(file.uri)
            val descriptor = context.contentResolver.openFileDescriptor(uri, "r") ?: throw FileNotFoundException()
            Scan.read(descriptor.detachFd(), file.name)
        } catch (e: Exception) {
            if (e !is BookException && e !is IOException && e !is RuntimeException) throw e
            library.use { it.skip(file.uri) }
            return
        }
        scan.use {
            val id = library.use { it.index(file.uri, scan, System.currentTimeMillis()) } ?: return
            if (covers.exists(id)) return
            val image = scan.cover() ?: return
            if (covers.save(id, image)) withContext(Dispatchers.Main.immediate) { covers.markSaved(id) }
        }
    }

    private fun nameOf(tree: Uri): String {
        val id = DocumentsContract.getTreeDocumentId(tree)
        val document = DocumentsContract.buildDocumentUriUsingTree(tree, id)
        val name = runCatching {
            context.contentResolver.query(document, arrayOf(Document.COLUMN_DISPLAY_NAME), null, null, null)
                ?.use { if (it.moveToFirst()) it.getString(0) else null }
        }.getOrNull()
        return name?.ifBlank { null } ?: id.substringAfterLast('/').substringAfterLast(':').ifBlank { "Books" }
    }

    private fun millisSince(start: Long) = (System.nanoTime() - start) / 1_000_000

    private companion object {
        const val THREADS = 3
        const val BATCH = 400
        const val STALE = 2 * 60 * 1000L
        val COLUMNS = arrayOf(
            Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE, Document.COLUMN_SIZE,
            Document.COLUMN_LAST_MODIFIED,
        )
        val WORKERS = Executors.newFixedThreadPool(THREADS) { task ->
            Thread({
                Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND)
                task.run()
            }, "recto-scan")
        }
    }
}
