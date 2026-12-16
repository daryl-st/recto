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
import com.ryuk.recto.core.BookStats
import com.ryuk.recto.core.Period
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

enum class HomePage { Shelf, Search, Notebook, Reading, Settings }

/** A book that needs a password before it can be opened. */
data class Locked(val uri: Uri, val id: Long, val place: Place?, val found: String, val wrong: Boolean)

/** A short notice, perhaps with something to do about it. */
class Message(val text: String, val action: String? = null, val onAction: () -> Unit = {})

class AppModel(application: Application) : AndroidViewModel(application) {
    val library = Library(application, viewModelScope).also { it.onSaveFailed = { message = Message("Recto can't save to your library. Your phone may be out of space.") } }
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
    val bedtime = Bedtime(viewModelScope, setVolume = { aloud.volume = it }) { aloud.pause() }

    /** Kept here, so the results are still there after looking into a book. */
    val finder = LibraryFinder(library, search, viewModelScope)

    /** What covers the shelf, if anything. */
    var page by mutableStateOf(HomePage.Shelf)

    /** A look back fills the screen, so the dock steps aside. */
    var isReviewing by mutableStateOf(false)

    /** The top of the Reading page as last loaded, shown at once on coming back while it is loaded again. */
    var lastReading: ReadingTop? = null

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

    /** Where the book on screen was opened from. */
    var openUri: Uri? = null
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

    /** Places reached in the open book, with when, for the reading speed. */
    private var moves: kotlinx.coroutines.channels.Channel<Pair<Place, Long>>? = null
    private var counting: Job? = null

    init {
        viewModelScope.launch {
            val report = withContext(Dispatchers.IO) { com.ryuk.recto.data.Crashes.takeLast(application) } ?: return@launch
            message = Message("Recto closed unexpectedly last time.", "Share report") { shareReport(report) }
        }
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

    /** Passes a crash report to whatever app the reader picks, such as email. */
    private fun shareReport(report: String) {
        val send = Intent(Intent.ACTION_SEND).setType("text/plain")
            .putExtra(Intent.EXTRA_SUBJECT, "Recto crash report")
            .putExtra(Intent.EXTRA_TEXT, report)
        val chooser = Intent.createChooser(send, "Share the report").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { getApplication<Application>().startActivity(chooser) }
    }

    /** Android is short of memory: give back what can be made again. */
    fun trim(level: Int) {
        // Out of sight, everything can go; while in use, half.
        val hard = level >= android.content.ComponentCallbacks2.TRIM_MEMORY_BACKGROUND
        // Covers are not on screen while reading.
        covers.trim(hard || isReading)
        reader?.trim(hard)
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

    /** A locked PDF waiting for its password, and whether the last one tried was wrong. */
    var locked by mutableStateOf<Locked?>(null)
        private set

    /** Tries [password] on the locked book, or gives up if it is null. */
    fun unlock(password: String?) {
        val book = locked ?: return
        locked = null
        if (password != null) open(book.uri, book.id, book.place, book.found, password)
    }

    fun open(uri: Uri, id: Long = 0, place: Place? = null, found: String = "", password: String? = null) {
        val started = System.nanoTime()
        // Books sent by other apps may be readable only once; still open them.
        val lasting = id != 0L || runCatching {
            getApplication<Application>().contentResolver
                .takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }.isSuccess
        close()
        isReading = true
        openId = id
        openUri = uri
        scanner.paused.value = true
        opening = viewModelScope.launch {
            var book: Book? = null
            try {
                var address = uri
                val info = withContext(Dispatchers.IO) {
                    val (opened, at) = try {
                        files.open(uri, id, password)
                    } catch (e: BookException.Password) {
                        // A password that opened it before is kept on this phone.
                        val print = if (password == null) runCatching { files.fingerprint(uri) }.getOrNull() else null
                        val known = print?.let { library.use { store -> store.password(it) } }
                        known?.let { runCatching { files.open(uri, id, it) }.getOrNull() } ?: throw e
                    }
                    book = opened
                    address = at
                    // Without room to keep it, it is asked for again next time.
                    if (password != null) runCatching { library.use { it.savePassword(opened.fingerprint(), password) } }
                    opened.info()
                }
                val opened = book ?: return@launch
                val entry = library.recordOpen(opened, if (lasting) address.toString() else "")
                openId = entry.id
                val onMoved = { position: Position, progress: Float ->
                    clock.tick()
                    // Listening is not reading, so it says nothing about the speed.
                    val place = if (aloud.narrator.isPlaying) NOWHERE else Place(position.chapter.toInt(), position.offset.toInt())
                    moves?.trySend(place to SystemClock.elapsedRealtime())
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
                countWords(reader)
                marks = Marks(library, entry.id, opened, reader, viewModelScope, ::remove, ::storageFailed)
                bookFinder = BookFinder(opened, search, reader, viewModelScope).also { if (found.isNotEmpty()) it.look(found, place) }
                // A book that was not on the shelf before can now be found there.
                if (id == 0L) search.catchUp()
                if (lasting && !covers.exists(entry.id)) saveCover(entry.id, opened, info)
            } catch (e: BookException.Password) {
                isReading = false
                locked = Locked(uri, id, place, found, wrong = password != null)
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

    /** Tells the clock how many words each move went past. */
    private fun countWords(reader: OpenBook) {
        val channel = kotlinx.coroutines.channels.Channel<Pair<Place, Long>>(kotlinx.coroutines.channels.Channel.UNLIMITED)
        moves = channel
        val count = WordCount(reader)
        counting = viewModelScope.launch {
            var from = reader.readingFrom
            for ((place, at) in channel) {
                val moved = if (place == NOWHERE || from == NOWHERE) null else try {
                    count.between(from, place)
                } catch (e: BookException) {
                    null
                }
                from = place
                clock.moved(moved?.words ?: -1, at, moved?.unspaced ?: 0)
            }
        }
    }

    fun close() {
        opening?.cancel()
        moves?.close()
        moves = null
        counting?.cancel()
        counting = null
        clock.stop()
        aloud.stop()
        bedtime.stop()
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

    /** Reading on the days from [from] up to [to], counted from 1970 where the reader is. */
    suspend fun period(from: Long, to: Long): Period? = try {
        val zone = java.time.ZoneId.systemDefault()
        val since = java.time.LocalDate.ofEpochDay(from).atStartOfDay(zone).toInstant().toEpochMilli()
        val until = java.time.LocalDate.ofEpochDay(to).atStartOfDay(zone).toInstant().toEpochMilli()
        library.use { it.period(from, to, since, until) }
    } catch (e: BookException) {
        Log.w("Recto", "could not read the reading time", e)
        null
    }

    /**
     * A passage highlighted from [since] up to [until], in milliseconds, worth
     * showing again: one with a note if there is one, else one of a good length.
     */
    suspend fun keptIn(since: Long, until: Long): Pair<Annotation, MarkedBook>? = try {
        library.use { it.markedBooks() }
            .flatMap { book -> book.annotations.filter { it.start != it.end && it.createdAt in since until until && it.quote.trim().length in 20..600 }.map { it to book } }
            .maxByOrNull { (mark, _) -> (if (mark.note.isNotBlank()) 1_000 else 0) - kotlin.math.abs(mark.quote.length - 160) }
    } catch (e: BookException) {
        Log.w("Recto", "could not read annotations", e)
        null
    }

    suspend fun bookStats(book: Long): BookStats? = try {
        library.use { it.bookStats(book) }
    } catch (e: BookException) {
        Log.w("Recto", "could not read the reading time", e)
        null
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
        is BookException.Password -> "This file needs a password."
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

/** Not a place: the reader was listening. */
private val NOWHERE = Place(-1, -1)
