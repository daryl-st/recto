package com.ryuk.recto.data

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.Settings.Global
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.ryuk.recto.core.BookException
import java.io.IOException
import java.security.MessageDigest
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Keeps reading places and annotations the same on several devices, through
 * a folder that another app, such as Syncthing, keeps the same everywhere.
 * Each device writes only its own file, `recto-<id>.json`, and reads the
 * others' (docs/sync.md). Recto itself never goes online.
 */
class Sync(private val context: Context, private val library: Library, private val scope: CoroutineScope) {
    // Not with the settings, so that a backup never carries them to another device.
    private val prefs = context.getSharedPreferences("sync", Context.MODE_PRIVATE)
    private val lock = Mutex()

    /** The folder, or null if this device does not sync. */
    var folder by mutableStateOf(prefs.getString(FOLDER, null)?.let(Uri::parse))
        private set

    /** What the folder is called. */
    var folderName by mutableStateOf(prefs.getString(NAME, null).orEmpty())
        private set

    /** What happened last, for the screen. */
    var status by mutableStateOf<String?>(null)
        private set

    /** When it last went well, in milliseconds since 1970, or 0. */
    var syncedAt by mutableStateOf(prefs.getLong(SYNCED, 0))
        private set

    /** Called when something came in from another device. */
    var onChanged: () -> Unit = {}

    private val device: String
        get() = prefs.getString(DEVICE, null) ?: UUID.randomUUID().toString().replace("-", "").also {
            prefs.edit().putString(DEVICE, it).apply()
        }

    private val ownName get() = "recto-$device.json"

    fun choose(tree: Uri) {
        val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        try {
            context.contentResolver.takePersistableUriPermission(tree, flags)
        } catch (e: SecurityException) {
            status = "Recto can't write to that folder."
            return
        }
        folder?.let(::release)
        folderName = nameOf(tree)
        prefs.edit().putString(FOLDER, tree.toString()).putString(NAME, folderName).remove(WRITTEN).remove(OWN).apply()
        prefs.all.keys.filter { it.startsWith(SEEN) }.forEach { prefs.edit().remove(it).apply() }
        folder = tree
        now()
    }

    fun stop() {
        folder?.let(::release)
        prefs.edit().remove(FOLDER).remove(NAME).remove(WRITTEN).remove(OWN).remove(SYNCED).apply()
        syncedAt = 0
        folder = null
        status = null
    }

    private fun release(tree: Uri) {
        // The same folder may also be a book folder, which keeps its own reading permission.
        runCatching {
            context.contentResolver.releasePersistableUriPermission(tree, Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        }
    }

    /** Takes in what other devices wrote, then writes what this one knows. */
    fun now() {
        val tree = folder ?: return
        scope.launch {
            withContext(NonCancellable) {
                lock.withLock { run(tree, read = true) }
            }
        }
    }

    /** Writes what this one knows, after reading or changing something. */
    fun write() {
        val tree = folder ?: return
        scope.launch {
            withContext(NonCancellable) {
                lock.withLock { run(tree, read = false) }
            }
        }
    }

    private suspend fun run(tree: Uri, read: Boolean) {
        try {
            var changed = false
            val files = withContext(Dispatchers.IO) { list(tree) }
            if (read) {
                for (file in files) {
                    if (!file.name.startsWith("recto-") || !file.name.endsWith(".json") || file.name == ownName ||
                        file.uri.toString() == prefs.getString(OWN, null)
                    ) continue
                    val seen = "${file.modified}:${file.size}"
                    if (prefs.getString(SEEN + file.name, null) == seen || file.size > MAX) continue
                    val text = withContext(Dispatchers.IO) { readText(file.uri) } ?: continue
                    try {
                        val merged = library.use { it.mergeSync(text) }
                        if (merged.books > 0u || merged.annotations > 0u) changed = true
                    } catch (e: BookException.Malformed) {
                        // Half written, perhaps; it will be read again once it changes.
                        Log.w("Recto", "could not read ${file.name}", e)
                    }
                    prefs.edit().putString(SEEN + file.name, seen).apply()
                }
            }
            val name = Global.getString(context.contentResolver, Global.DEVICE_NAME) ?: Build.MODEL
            // The time of writing is left out when comparing, so an unchanged library is not written again.
            val same = library.use { it.syncFile(device, name, 0) }.sha256()
            // A folder may have given the file another name when it was made.
            val own = files.firstOrNull { it.name == ownName || it.uri.toString() == prefs.getString(OWN, null) }
            if (same != prefs.getString(WRITTEN, null) || own == null) {
                val text = library.use { it.syncFile(device, name, System.currentTimeMillis()) }
                val written = withContext(Dispatchers.IO) { writeText(tree, own?.uri, text) }
                prefs.edit().putString(WRITTEN, same).putString(OWN, written.toString()).apply()
            }
            status = null
            syncedAt = System.currentTimeMillis()
            prefs.edit().putLong(SYNCED, syncedAt).apply()
            if (changed) {
                library.refresh()
                onChanged()
            }
        } catch (e: Exception) {
            if (e !is IOException && e !is SecurityException && e !is BookException && e !is IllegalArgumentException) throw e
            Log.w("Recto", "could not sync", e)
            status = "Recto can't reach the sync folder right now."
        }
    }

    private fun nameOf(tree: Uri): String = runCatching {
        val document = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
        context.contentResolver.query(document, arrayOf(Document.COLUMN_DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null }
    }.getOrNull() ?: "Sync folder"

    private class Entry(val uri: Uri, val name: String, val size: Long, val modified: Long)

    private fun list(tree: Uri): List<Entry> {
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
        val columns = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_SIZE, Document.COLUMN_LAST_MODIFIED)
        val cursor = try {
            context.contentResolver.query(children, columns, null, null, null)
        } catch (e: RuntimeException) {
            throw IOException(e)
        } ?: throw IOException("no folder")
        return cursor.use {
            List(it.count) { row ->
                it.moveToPosition(row)
                Entry(DocumentsContract.buildDocumentUriUsingTree(tree, it.getString(0)), it.getString(1).orEmpty(), it.getLong(2), it.getLong(3))
            }
        }
    }

    private fun readText(uri: Uri): String? = runCatching {
        context.contentResolver.openInputStream(uri)?.use { it.readAtMost(MAX + 1) }?.takeIf { it.size <= MAX }?.decodeToString()
    }.getOrNull()

    private fun writeText(tree: Uri, existing: Uri?, text: String): Uri {
        val resolver = context.contentResolver
        val target = existing ?: run {
            val parent = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
            DocumentsContract.createDocument(resolver, parent, "application/json", ownName) ?: throw IOException("could not create")
        }
        // "wt" empties the file first; a shorter file must not keep the end of a longer one.
        resolver.openOutputStream(target, "wt")?.use { it.write(text.encodeToByteArray()) } ?: throw IOException("could not write")
        return target
    }

    private fun String.sha256() = MessageDigest.getInstance("SHA-256").digest(encodeToByteArray()).joinToString("") { "%02x".format(it) }

    private companion object {
        const val FOLDER = "folder"
        const val NAME = "name"
        const val SYNCED = "synced"
        const val DEVICE = "device"
        const val WRITTEN = "written"
        const val OWN = "own"
        const val SEEN = "seen:"
        const val MAX = 64 * 1024 * 1024
    }
}
