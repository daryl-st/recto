package com.ryuk.recto.ui

import android.app.Application
import android.content.Intent
import android.net.Uri
import android.os.SystemClock
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.ryuk.recto.core.Annotation
import com.ryuk.recto.core.Book
import com.ryuk.recto.core.BookException
import com.ryuk.recto.core.BookInfo
import com.ryuk.recto.core.MarkedBook
import com.ryuk.recto.core.Position
import com.ryuk.recto.core.ReadingDay
import com.ryuk.recto.core.ShelfBook
import com.ryuk.recto.core.Store
import com.ryuk.recto.core.markdown
import com.ryuk.recto.core.normalizerVersion
import com.ryuk.recto.data.Arranger
import com.ryuk.recto.data.BookFiles
import com.ryuk.recto.data.Covers
import com.ryuk.recto.data.Library
import com.ryuk.recto.data.Lookup
import com.ryuk.recto.data.Migration
import com.ryuk.recto.data.ReadingClock
import com.ryuk.recto.data.Scanner
import com.ryuk.recto.data.Search
import com.ryuk.recto.data.readAtMost
import com.ryuk.recto.data.Settings
import com.ryuk.recto.data.Shelf
import com.ryuk.recto.data.Sync
import com.ryuk.recto.data.ShelfView
import com.ryuk.recto.layout.PageFormat
import com.ryuk.recto.speech.ReadAloud
import com.ryuk.recto.speech.Silence
import java.io.FileNotFoundException
import java.io.IOException
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

enum class HomePage { Shelf, Search, Notebook }

/** A short notice, perhaps with something to do about it. */
class Message(val text: String, val action: String? = null, val onAction: () -> Unit = {})

class AppModel(application: Application) : AndroidViewModel(application) {
    val library = Library(application, viewModelScope)
    val settings = Settings(application)
    val covers = Covers(application)
    val scanner = Scanner(application, library, covers, viewModelScope)
    private val files = BookFiles(application, library)
    private val search = Search(application, library, files, scanner.paused, viewModelScope)
    private val arranger = Arranger()
    val migration = Migration(application, library, files)
    val sync = Sync(application, library, viewModelScope).also {
        it.onChanged = {
            // The open book's place is left alone: the page should not jump while being read.
            if (isReading) marks?.reload() else if (page == HomePage.Notebook) readNotebook()
        }
    }

    /** Set when an app's files were not where Recto looked, so someone should choose the folder. */
    var askForFolder by mutableStateOf<Migration.App?>(null)

    val lookup = Lookup(application)
    /** While a voice is reading, the volume keys are for its volume. */
    val keys: PageKeys = PageKeys { settings.volumeKeys && !aloud.narrator.isPlaying }
    val aloud: ReadAloud = ReadAloud(application, viewModelScope, settings, keys::slide, ::onSilence)
    private val clock = ReadingClock(SystemClock::elapsedRealtime, library::addReading)

    /** Kept here, so the results are still there after looking into a book. */
    val finder = LibraryFinder(library, search, viewModelScope)

    /** What covers the shelf, if anything. */
    var page by mutableStateOf(HomePage.Shelf)

    /** Null until it was read. */
    var notebook by mutableStateOf<List<MarkedBook>?>(null)
        private set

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
    var reader by mutableStateOf<OpenBook?>(null)
        private set
    var marks by mutableStateOf<Marks?>(null)
        private set
    var bookFinder by mutableStateOf<BookFinder?>(null)
        private set
    var message by mutableStateOf<Message?>(null)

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
            scanner.onFinished = search::catchUp
            scanner.scanIfStale()
            search.catchUp()
            sync.now()
        }
    }

    /**
     * Brings over what another app knows. For KOReader, [from] is a folder,
     * or null to look in the library's folders first.
     */
    fun bringOver(app: Migration.App, from: Uri?) {
        if (migration.isRunning) return
        viewModelScope.launch {
            val outcome = withContext(NonCancellable) {
                if (app == Migration.App.KOReader) migration.fromKOReader(from) else migration.fromBackup(app, from ?: return@withContext null)
            } ?: return@launch
            if (outcome.foundNothing && app == Migration.App.KOReader && from == null) {
                askForFolder = app
                return@launch
            }
            message = Message(outcome.text)
            if (page == HomePage.Notebook) readNotebook()
            sync.write()
        }
    }

    fun show(value: ShelfView) {
        if (value.sort != view.sort) settings.choose(value.sort)
        view = value
    }

    fun onLeave() {
        keys.isVisible = false
        clock.pause()
        sync.write()
    }

    fun onReturn() {
        clock.resume()
        keys.isVisible = true
        if (shelf != null) {
            scanner.scanIfStale()
            sync.now()
        }
    }

    /** Takes a book that was picked by hand off the shelf. */
    fun forget(book: ShelfBook) = library.change { store ->
        store.forget(book.id).forEach(scanner::release)
    }

    fun updateFormat(value: PageFormat) {
        format = value
        (reader as? Reader)?.let { it.setFormat(value.inLanguageOf(it.info)) }
    }

    /** Optionally at a [place] instead of where reading stopped, with [found] marked. */
    fun open(book: ShelfBook, place: Place? = null, found: String = "") = open(Uri.parse(book.uri), book.id, place, found)

    /** Opens a book at one of its annotations. */
    fun open(annotation: Annotation) {
        val book = library.books?.firstOrNull { it.id == annotation.book }
        if (book != null) open(book, annotation.place) else message = Message("This book is no longer on your shelf.")
    }

    fun open(uri: Uri, id: Long = 0, place: Place? = null, found: String = "") {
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
                    val (opened, at) = files.open(uri, id)
                    book = opened
                    address = at
                    opened.info()
                }
                val opened = book ?: return@launch
                val entry = library.recordOpen(opened, if (lasting) address.toString() else "")
                openId = entry.id
                val onMoved = { position: Position, progress: Float -> 
                    clock.tick()
                    library.savePosition(entry.id, position, progress)
                }
                val pages = info.pages
                // Fixed pages have no text to style.
                val style = if (pages == null) library.use { it.style(entry.id) } else ""
                settings.enter(style) { library.saveStyle(entry.id, it) }
                val reader = if (pages != null) {
                    val key = opened.fingerprint()
                    PageReader(
                        opened, info, entry.position, normalizerVersion(), viewModelScope, started, place,
                        settings.isRightToLeft(key, pages.rightToLeft), { settings.chooseDirection(key, it) }, onMoved,
                    )
                } else {
                    Reader(opened, info, entry.position, normalizerVersion(), viewModelScope, started, goal = place, onMoved = onMoved).also { reader ->
                        // With a style of its own, the right format follows at once. Using this one first would be seen.
                        if (!settings.hasOwnStyle) format?.let { reader.setFormat(it.inLanguageOf(info)) }
                    }
                }
                book = null
                this@AppModel.reader = reader
                clock.start(entry.id)
                marks = Marks(library, entry.id, opened, reader, viewModelScope, ::remove, ::storageFailed)
                bookFinder = BookFinder(opened, search, reader, viewModelScope).also { if (found.isNotEmpty()) it.look(found, place) }
                // A book that was not on the shelf before can now be found there.
                if (id == 0L) search.catchUp()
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
        clock.stop()
        aloud.stop()
        settings.leave()
        bookFinder?.close()
        bookFinder = null
        marks = null
        if (reader != null) {
            reader?.close()
            reader = null
            if (page == HomePage.Notebook) readNotebook()
            // The shelf must be right in its first frame, not a moment later.
            library.settle()
            library.books?.let { shelf = arranger.arrange(it, library.collections, view) }
            sync.write()
        }
        isReading = false
    }

    override fun onCleared() = close()

    /** Days with reading since [since], in one book or in all if [book] is 0. */
    suspend fun reading(book: Long = 0, since: Long = 0): List<ReadingDay> = try {
        library.use { it.reading(book, since) }
    } catch (e: BookException) {
        Log.w("Recto", "could not read the reading time", e)
        emptyList()
    }

    fun readNotebook() {
        viewModelScope.launch {
            notebook = try {
                library.use { it.markedBooks() }
            } catch (e: BookException) {
                Log.w("Recto", "could not read annotations", e)
                emptyList()
            }
        }
    }

    /** Removes a bookmark, highlight or note, and offers to bring it back. */
    fun remove(annotation: Annotation, quietly: Boolean = false) {
        change { it.removeAnnotation(annotation.id) }
        if (quietly) return
        val what = if (annotation.isBookmark) "Bookmark" else if (annotation.note.isEmpty()) "Highlight" else "Note"
        message = Message("$what removed", "Undo") {
            val open = marks.takeIf { openId == annotation.book }
            if (open != null) open.save(annotation) else change { it.saveAnnotation(annotation) }
        }
    }

    private fun change(block: (Store) -> Unit) {
        viewModelScope.launch {
            withContext(NonCancellable) {
                try {
                    library.use(block)
                } catch (e: BookException) {
                    Log.w("Recto", "could not change annotations", e)
                    storageFailed()
                }
            }
            if (page == HomePage.Notebook) readNotebook()
        }
    }

    /** Writes the annotations of one book, or of all if [book] is 0, as Markdown. */
    fun export(to: Uri, book: Long) = save(to, "Saved") {
        val marked = library.use { store -> store.markedBooks().filter { book == 0L || it.id == book } }
        withContext(Dispatchers.IO) { markdown(marked) }
    }

    fun backUp(to: Uri) = save(to, "Backup saved") {
        val chosen = settings.export()
        library.use { it.backup(chosen, System.currentTimeMillis()) }
    }

    /** Adds what a backup holds to the library. */
    fun restore(from: Uri) {
        viewModelScope.launch {
            message = try {
                val text = withContext(Dispatchers.IO) {
                    val source = getApplication<Application>().contentResolver.openInputStream(from) ?: throw FileNotFoundException()
                    val bytes = source.use { it.readAtMost(MAX_BACKUP + 1) }
                    if (bytes.size > MAX_BACKUP) throw BookException.Malformed("too large")
                    bytes.decodeToString()
                }
                val restored = withContext(NonCancellable) { library.use { it.restore(text) } }
                settings.restore(restored.settings)
                sync.write()
                view = view.copy(sort = settings.sort)
                library.refresh()
                val known = library.books.orEmpty().isNotEmpty()
                val books = if (restored.books == 1u) "1 book" else "${restored.books} books"
                Message(if (known) "Restored $books" else "Restored $books. Now add the folder where you keep them.")
            } catch (e: BookException.Malformed) {
                Message("This file isn't a Recto backup.")
            } catch (e: BookException.Unsupported) {
                Message("This backup was made by a newer Recto.")
            } catch (e: BookException) {
                Log.w("Recto", "could not restore", e)
                Message("Recto can't save to your library. Your phone may be out of space.")
            } catch (e: Exception) {
                if (e !is IOException && e !is SecurityException) throw e
                Message("Recto can't read that file.")
            }
        }
    }

    private fun save(to: Uri, done: String, text: suspend () -> String) {
        viewModelScope.launch {
            message = try {
                val text = text()
                withContext(Dispatchers.IO) {
                    val out = getApplication<Application>().contentResolver.openOutputStream(to, "wt") ?: throw FileNotFoundException()
                    out.use { it.write(text.toByteArray()) }
                }
                Message(done)
            } catch (e: Exception) {
                if (e !is BookException && e !is IOException && e !is SecurityException) throw e
                Log.w("Recto", "could not export", e)
                Message("Recto couldn't save the file there.")
            }
        }
    }

    private fun onSilence(why: Silence, locale: Locale) {
        val settings = { ->
            runCatching {
                getApplication<Application>().startActivity(Intent("com.android.settings.TTS_SETTINGS").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
            Unit
        }
        message = when (why) {
            Silence.NoEngine -> Message("Your phone has no voice for reading aloud.", "Settings", settings)
            Silence.NoVoice -> Message("Your phone has no offline voice for ${locale.getDisplayLanguage(Locale.ENGLISH)}.", "Settings", settings)
            Silence.NothingToRead -> Message("There is no text to read aloud from here.")
        }
    }

    private fun storageFailed() {
        message = Message("Recto can't save to your library. Your phone may be out of space.")
    }

    private fun fail(error: Exception) {
        isReading = false
        message = Message(reason(error))
    }

    private fun reason(error: Exception) = when (error) {
        is BookException.Protected -> "This book is protected by DRM, so Recto can't open it."
        is BookException.Password -> "This file needs a password, and Recto can't open those yet."
        is BookException.Unsupported -> "Recto can't read this kind of file yet."
        is BookException.Malformed -> "This book is damaged and can't be opened."
        is BookException.Storage -> "Recto can't save to your library. Your phone may be out of space."
        else -> "Recto can't reach this file. It may have been moved or deleted."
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

/** As large as the core accepts. */
private const val MAX_BACKUP = 64 shl 20
