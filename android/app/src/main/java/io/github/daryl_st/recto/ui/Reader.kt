package io.github.daryl_st.recto.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Log
import android.util.Size
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.daryl_st.recto.core.Book
import io.github.daryl_st.recto.core.BookInfo
import io.github.daryl_st.recto.core.Chapter
import io.github.daryl_st.recto.core.TocEntry
import io.github.daryl_st.recto.core.normalizerVersion
import io.github.daryl_st.recto.data.Position
import io.github.daryl_st.recto.layout.Page
import io.github.daryl_st.recto.layout.PageFormat
import io.github.daryl_st.recto.layout.Typesetter
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The page area in pixels and the text size, as decided by the screen. */
data class Viewport(val width: Int, val height: Int, val textSize: Float, val density: Float)

private class Paged(val chapter: Chapter, val pages: List<Page>, val complete: Boolean)

/**
 * One open book. State is read and changed on the main thread; parsing and
 * layout run on one worker, whatever the reader is looking at first.
 */
class Reader(
    private val book: Book,
    val info: BookInfo,
    start: Position,
    private val scope: CoroutineScope,
    private val startedAt: Long,
    private val onMoved: (Position, Float) -> Unit,
) {
    private val worker = LAYOUT.asCoroutineDispatcher()
    private val weights = info.chapterWeights.map { it.toLong().coerceAtLeast(1) }
    private val before = weights.runningFold(0L, Long::plus)
    private val imageSizes = ConcurrentHashMap<String, Size>()
    private val chapters = ConcurrentHashMap<Int, Chapter>()

    private var viewport: Viewport? = null
    private var typesetter: Typesetter? = null
    private var paged by mutableStateOf(emptyMap<Int, Paged>())
    private var position = start.copy(chapter = start.chapter.coerceIn(weights.indices))
    private var loading: Job? = null
    private var drawn = false

    var current by mutableStateOf<Page?>(null)
        private set
    var failed by mutableStateOf(false)
        private set

    val previous get() = neighbor(-1)
    val next get() = neighbor(1)

    fun setViewport(value: Viewport) {
        if (value == viewport) return
        viewport = value
        val locale = info.language?.let(Locale::forLanguageTag)?.takeIf { it.language.isNotEmpty() } ?: Locale.getDefault()
        typesetter = Typesetter(
            PageFormat(value.width, value.height, value.textSize, value.density, locale), ::imageSize,
        )
        show(position)
    }

    /** Moves one page. Returns false when there is none, or it is not ready. */
    fun turn(direction: Int): Boolean {
        val page = neighbor(direction) ?: return false
        current = page
        moved(page)
        load()
        return true
    }

    fun open(entry: TocEntry) = jump(entry.chapter.toInt(), entry.anchor)

    fun follow(link: String) {
        book.resolveLink(link)?.let { jump(it.chapter.toInt(), it.anchor) }
    }

    fun seek(fraction: Float) {
        val target = (fraction.coerceIn(0f, 1f) * before.last()).toLong().coerceAtMost(before.last() - 1)
        val chapter = before.indexOfLast { it <= target }.coerceIn(weights.indices)
        val inside = (target - before[chapter]).toFloat() / weights[chapter]
        scope.launch {
            val length = withContext(worker) { chapterAt(chapter)?.length?.toInt() } ?: return@launch
            show(Position(chapter, (inside * length).toInt()))
        }
    }

    fun progress(page: Page): Float {
        val length = paged[page.chapter]?.chapter?.length?.toFloat()?.coerceAtLeast(1f) ?: return 0f
        // The last page reads as finished.
        val offset = if (page.chapter == weights.lastIndex && page.end > length) length else page.start.toFloat()
        return (before[page.chapter] + weights[page.chapter] * (offset / length)) / before.last()
    }

    /** Title of the section that contains the page. */
    fun title(page: Page): String {
        val anchors = paged[page.chapter]?.chapter?.anchors.orEmpty()
        return info.toc.lastOrNull { entry ->
            val chapter = entry.chapter.toInt()
            chapter < page.chapter || chapter == page.chapter &&
                (entry.anchor == null || anchors.any { it.id == entry.anchor && it.offset.toInt() < page.end })
        }?.title.orEmpty()
    }

    suspend fun bitmap(path: String, width: Int): Bitmap? = withContext(worker) {
        val bytes = runCatching { book.resource(path) }.getOrNull() ?: return@withContext null
        decodeBitmap(bytes, width)
    }

    /** Called from the first draw, to measure the time from tap to text. */
    fun onDrawn() {
        if (drawn) return
        drawn = true
        Log.i("RectoPerf", "first page after ${(System.nanoTime() - startedAt) / 1_000_000} ms")
    }

    fun close() {
        loading?.cancel()
        // After any running layout, so the book is not freed under it.
        LAYOUT.execute { book.destroy() }
    }

    private fun jump(chapter: Int, anchor: String?) {
        if (anchor == null) return show(Position(chapter))
        scope.launch {
            val anchors = withContext(worker) { chapterAt(chapter)?.anchors }.orEmpty()
            show(Position(chapter, anchors.firstOrNull { it.id == anchor }?.offset?.toInt() ?: 0))
        }
    }

    private fun show(target: Position) {
        position = target
        val typesetter = typesetter ?: return
        loading?.cancel()
        loading = scope.launch {
            paged = emptyMap()
            var chapter = target.chapter
            var offset = target.offset
            // Skip chapters without content, such as a cover with no image.
            while (chapter in weights.indices) {
                val found = paginate(typesetter, chapter) { pages, _ -> showPage(pages, offset) }
                if (found) break
                chapter++
                offset = 0
            }
            if (current == null) failed = true
            extend(typesetter)
        }
    }

    private fun showPage(pages: List<Page>, offset: Int) {
        val page = pages.lastOrNull { it.start <= offset } ?: pages.firstOrNull() ?: return
        val shown = current
        if (shown == null || shown.chapter != page.chapter || shown.start != page.start || shown !in pages) {
            current = page
            moved(page, keepPosition = true)
        }
    }

    /**
     * Lays out a chapter. [publish] gets the pages once the wanted one and its
     * successor exist, then again when the chapter is complete.
     */
    private suspend fun paginate(typesetter: Typesetter, index: Int, publish: (List<Page>, Boolean) -> Unit): Boolean {
        val wanted = if (index == position.chapter) position.offset else 0
        val chapter = withContext(worker) { chapterAt(index) } ?: return false
        val pages = ArrayList<Page>()
        suspend fun deliver(complete: Boolean) {
            val snapshot = pages.toList()
            paged = paged + (index to Paged(chapter, snapshot, complete))
            if (snapshot.isNotEmpty()) publish(snapshot, complete)
        }
        val started = System.nanoTime()
        var early: Job? = null
        withContext(worker) {
            val context = coroutineContext
            typesetter.paginate(index, chapter) { page ->
                pages += page
                if (early == null && page.start > wanted) {
                    val snapshot = pages.toList()
                    early = scope.launch {
                        if (context.isActive && this@Reader.typesetter === typesetter && paged[index] == null) {
                            paged = paged + (index to Paged(chapter, snapshot, false))
                            publish(snapshot, false)
                        }
                    }
                }
                context.isActive
            }
        }
        early?.join()
        deliver(true)
        Log.d("RectoPerf", "chapter $index: ${pages.size} pages in ${(System.nanoTime() - started) / 1_000_000} ms")
        return pages.isNotEmpty()
    }

    /** Makes sure the chapters around the current page are ready. */
    private fun load() {
        val typesetter = typesetter ?: return
        val page = current ?: return
        if (loading?.isActive == true) return
        if (hasNeighbor(page.chapter, 1) && hasNeighbor(page.chapter, -1)) return
        loading = scope.launch { extend(typesetter) }
    }

    private suspend fun extend(typesetter: Typesetter) {
        while (true) {
            val center = current?.chapter ?: return
            val missing = missing(center, 1) ?: missing(center, -1) ?: break
            val done = paginate(typesetter, missing) { _, _ -> }
            if (!done && paged[missing] == null) {
                // Unreadable chapter: treat it as empty and move on.
                paged = paged + (missing to Paged(Chapter(emptyList(), emptyList(), 0u), emptyList(), true))
            }
        }
        val center = current?.chapter ?: return
        val keep = (reach(center, -1)..reach(center, 1))
        paged = paged.filterKeys { it in keep }
        chapters.keys.retainAll { it in keep }
    }

    /** The nearest chapter with pages in that direction, or the last known. */
    private fun reach(chapter: Int, direction: Int): Int {
        var c = chapter + direction
        while (c in weights.indices && paged[c]?.pages?.isEmpty() == true) c += direction
        return c
    }

    private fun missing(chapter: Int, direction: Int) =
        reach(chapter, direction).takeIf { it in weights.indices && paged[it] == null }

    private fun hasNeighbor(chapter: Int, direction: Int) = missing(chapter, direction) == null

    private fun neighbor(direction: Int): Page? {
        val page = current ?: return null
        val here = paged[page.chapter] ?: return null
        here.pages.getOrNull(page.index + direction)?.let { return it }
        if (direction > 0 && !here.complete) return null
        val there = paged[reach(page.chapter, direction)] ?: return null
        return if (direction > 0) there.pages.firstOrNull() else there.pages.lastOrNull().takeIf { there.complete }
    }

    /**
     * After a new layout the page may start before the saved offset. Keeping
     * the offset stops the position drifting back with every font change.
     */
    private fun moved(page: Page, keepPosition: Boolean = false) {
        val inPage = position.chapter == page.chapter && position.offset in page.start until page.end
        if (!keepPosition || !inPage) position = Position(page.chapter, page.start)
        position = position.copy(quote = page.text.take(40), normalizer = normalizerVersion().toInt())
        onMoved(position, progress(page))
    }

    private fun chapterAt(index: Int): Chapter? =
        chapters[index] ?: runCatching { book.chapter(index.toUInt()) }.getOrNull()?.also { chapters[index] = it }

    private fun imageSize(path: String): Size? {
        imageSizes[path]?.let { return it }
        val bytes = runCatching { book.resource(path) }.getOrNull() ?: return null
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        return Size(bounds.outWidth, bounds.outHeight).also { imageSizes[path] = it }
    }

    companion object {
        private val LAYOUT = Executors.newSingleThreadExecutor { Thread(it, "recto-layout") }
    }
}

/** Decodes no larger than needed to fill [width] pixels. */
fun decodeBitmap(bytes: ByteArray, width: Int): Bitmap? {
    val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
    if (options.outWidth <= 0) return null
    var sample = 1
    while (options.outWidth / (sample * 2) >= width) sample *= 2
    options.inJustDecodeBounds = false
    options.inSampleSize = sample
    return runCatching { BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options) }.getOrNull()
}
