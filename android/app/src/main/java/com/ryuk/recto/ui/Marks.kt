package com.ryuk.recto.ui

import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.ryuk.recto.core.Annotation
import com.ryuk.recto.core.Book
import com.ryuk.recto.core.BookException
import com.ryuk.recto.data.Library
import com.ryuk.recto.layout.Stretch
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

val Annotation.isBookmark get() = start == end
val Annotation.place get() = Place(chapter.toInt(), start.toInt())

/** Bookmarks, highlights and notes of the open book. */
class Marks(
    private val library: Library,
    private val bookId: Long,
    private val book: Book,
    private val reader: OpenBook,
    private val scope: CoroutineScope,
    private val onRemoved: (Annotation, quietly: Boolean) -> Unit,
    private val onError: () -> Unit,
) {
    /** In reading order. */
    var all by mutableStateOf(emptyList<Annotation>())
        private set
    val highlights get() = all.filter { !it.isBookmark }
    val bookmarks get() = all.filter { it.isBookmark }

    /** The last color used, for the next note. */
    private var color = 0u

    init {
        load()
    }

    /** Reads them again, after another device changed them. */
    fun reload() = load()

    private fun load() {
        scope.launch {
            try {
                all = library.use { it.annotations(bookId) }
                if (all.isEmpty()) return@launch
                val moved = withContext(Dispatchers.IO) { book.relocateAnnotations(all) }
                for (annotation in moved) save(annotation)
            } catch (e: BookException) {
                Log.w("Recto", "could not read annotations", e)
            } catch (e: IllegalStateException) {
                // The book was closed meanwhile.
                ensureActive()
                throw e
            }
        }
    }

    fun on(page: Stretch) = all.filter { it.chapter.toInt() == page.chapter && it.start.toInt() < page.end && it.end.toInt() >= page.start }

    fun highlightAt(chapter: Int, offset: Int) =
        all.lastOrNull { !it.isBookmark && it.chapter.toInt() == chapter && offset >= it.start.toInt() && offset < it.end.toInt() }

    fun bookmarksOn(page: Stretch) = on(page).filter { it.isBookmark && it.start.toInt() >= page.start }

    fun toggleBookmark(page: Stretch) {
        val there = bookmarksOn(page)
        if (there.isNotEmpty()) {
            // Tapping again brings it back, so there is nothing to offer.
            all = all - there.toSet()
            return there.forEach { onRemoved(it, true) }
        }
        val reading = reader.position.takeIf { it.chapter.toInt() == page.chapter }?.offset?.toInt() ?: page.start
        val offset = reading.coerceIn(page.start, page.end - 1)
        save(reader.annotate(bookId, page.chapter, offset, offset))
    }

    /** Marks the selection, or changes the highlight that it came from. */
    fun highlight(selection: Selection, color: Int? = null, note: String? = null) {
        val old = all.firstOrNull { it.id == selection.editing }
        if (color != null) this.color = color.toUInt()
        val new = reader.annotate(bookId, selection.chapter, selection.start, selection.end)
        val range = if (old != null && selection.start == old.start.toInt() && selection.end == old.end.toInt()) old else new
        save(
            range.copy(
                id = old?.id ?: 0, createdAt = old?.createdAt ?: new.createdAt,
                color = color?.toUInt() ?: old?.color ?: this.color, note = note?.trim() ?: old?.note.orEmpty(),
            ),
        )
    }

    fun save(annotation: Annotation) {
        scope.launch {
            // Finishes even if the app is closing.
            withContext(NonCancellable) {
                try {
                    val id = library.use { it.saveAnnotation(annotation) }
                    all = (all.filter { it.id != id } + annotation.copy(id = id))
                        .sortedWith(compareBy({ it.chapter }, { it.start }, { it.id }))
                } catch (e: BookException) {
                    Log.w("Recto", "could not save an annotation", e)
                    onError()
                }
            }
        }
    }

    fun remove(annotation: Annotation) {
        all = all.filter { it.id != annotation.id }
        onRemoved(annotation, false)
    }
}
