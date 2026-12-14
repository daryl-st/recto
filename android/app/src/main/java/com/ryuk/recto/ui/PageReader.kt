package com.ryuk.recto.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapRegionDecoder
import android.graphics.Rect
import android.util.Log
import android.util.LruCache
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.graphics.createBitmap
import androidx.core.graphics.scale
import com.sun.jna.Native
import com.sun.jna.Pointer
import com.ryuk.recto.core.Annotation
import com.ryuk.recto.core.BookException
import com.ryuk.recto.core.BookInfo
import com.ryuk.recto.core.BookInterface
import com.ryuk.recto.core.Drawing
import com.ryuk.recto.core.Page
import com.ryuk.recto.core.Position
import com.ryuk.recto.core.TocEntry
import com.ryuk.recto.core.Viewport
import com.ryuk.recto.layout.Leaf
import com.ryuk.recto.layout.Link
import com.ryuk.recto.layout.Stretch
import com.ryuk.recto.layout.decodeBitmap
import com.ryuk.recto.layout.forScreen
import com.ryuk.recto.speech.Passage
import java.nio.ByteBuffer
import java.util.IdentityHashMap
import java.util.Locale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.roundToInt

/** A part of a page in pixels, when the whole page is [width] pixels wide. */
data class Piece(val page: Int, val width: Int, val area: Rect)

/**
 * One open book with fixed pages: a comic or a PDF. Each page is a chapter of
 * its own. State is read and changed on the main thread; pages are drawn in
 * the background, the ones on screen first.
 */
class PageReader(
    private val book: BookInterface,
    override val info: BookInfo,
    start: Position,
    private val normalizer: UInt,
    private val scope: CoroutineScope,
    private val startedAt: Long = System.nanoTime(),
    goal: Place? = null,
    isRightToLeft: Boolean = info.pages?.rightToLeft == true,
    private val onDirection: (Boolean) -> Unit = {},
    private val onMoved: (Position, Float) -> Unit,
) : OpenBook {
    val count = info.chapterWeights.size
    private val locale = info.language?.let(Locale::forLanguageTag) ?: Locale.getDefault()

    /** Sizes of the pages seen so far, in page units. */
    private val pages = mutableStateMapOf<Int, Page>()
    private val broken = mutableStateMapOf<Int, Boolean>()

    /** Text and links, of pages close to the one being read. */
    private val leaves = mutableStateMapOf<Int, Leaf>()

    private val pictures = object : LruCache<Piece, Bitmap>(CACHE) {
        override fun sizeOf(key: Piece, value: Bitmap) = value.allocationByteCount

        override fun entryRemoved(evicted: Boolean, key: Piece, old: Bitmap, new: Bitmap?) = retire(old)
    }

    /** How many places on screen show a picture. */
    private val holders = IdentityHashMap<Bitmap, Int>()
    private val regions = object : LruCache<Int, BitmapRegionDecoder>(2) {}

    /** The page being read. */
    var current by mutableIntStateOf(start.chapter.toInt().coerceIn(0, count - 1))
        private set

    /** Pages follow each other from right to left, as in manga. */
    var isRightToLeft by mutableStateOf(isRightToLeft)
        private set

    /** Changes when the reader jumps, and scrolling must start over there. */
    override var jumps by mutableIntStateOf(0)
        private set
    override var origin by mutableStateOf<Position?>(null)
        private set
    override var isAway by mutableStateOf(false)
        private set
    private var turns = 0
    private var isVisiting = false
    private var drawn = false
    private var isClosed = false

    override val hasText get() = !isComic
    var isComic by mutableStateOf(false)
        private set

    /** A web comic of long strips, which would be slivers if each had to fit the screen. */
    var isStrip by mutableStateOf(false)
        private set
    override val failed get() = broken[0] == true && count == 1
    override val position get() = at(current)
    override val here: Stretch? get() = leaf(current)

    init {
        if (goal != null && goal.chapter in 0 until count) {
            if (current > 0) origin = position
            isVisiting = true
            current = goal.chapter
        }
        // The content type is the same for every page, so any page tells it.
        scope.launch { measure(current) }
    }

    fun hasPage(index: Int) = index in 0 until count

    /** Height divided by width. Pages that were not measured yet count as like the others. */
    fun proportion(index: Int): Float {
        val page = pages[index] ?: pages[current] ?: pages.values.firstOrNull() ?: return 1.414f
        return (page.height / page.width).coerceIn(0.05f, 60f)
    }

    fun isBroken(index: Int) = broken[index] == true

    fun isMeasured(index: Int) = index in pages

    /** The page with its text, if that was read already. */
    fun leaf(index: Int): Leaf? = leaves[index] ?: pages[index]?.let { Leaf(index, it.width, it.height) }

    fun widthOf(index: Int) = pages[index]?.width ?: 1f

    suspend fun measure(index: Int) {
        if (index in pages || index in broken || !hasPage(index)) return
        val page = attempt(WORKER) { book.page(index.toUInt()) }
        if (isClosed) return
        if (page == null) broken[index] = true else {
            // Decided once, so that a single odd page does not change how the book is read.
            if (pages.isEmpty()) {
                isComic = page.image != null
                isStrip = isComic && page.height > STRIP * page.width
            }
            pages[index] = page
        }
    }

    /** Reads text and links, which touching and marking need. */
    suspend fun readText(index: Int) {
        measure(index)
        val page = pages[index] ?: return
        if (page.image != null || index in leaves) return
        val leaf = attempt(WORKER) {
            val text = book.pageText(index.toUInt())
            Leaf(index, page.width, page.height, text.text, text.boxes.toFloatArray(), book.pageLinks(index.toUInt()), locale)
        } ?: return
        leaves[index] = leaf
        if (leaves.size > KEPT) leaves.keys.toList().sortedBy { kotlin.math.abs(it - current) }.drop(KEPT).forEach(leaves::remove)
    }

    fun ready(piece: Piece): Bitmap? = pictures[piece]

    fun hold(picture: Bitmap) {
        holders.merge(picture, 1, Int::plus)
    }

    fun release(picture: Bitmap) {
        if (holders.merge(picture, -1, Int::plus) == 0) {
            holders.remove(picture)
            if (pictures.snapshot().values.none { it === picture }) retire(picture)
        }
    }

    /**
     * Frees a picture that is no longer kept, unless it is on screen. The
     * garbage collector would let a hundred megabytes of them pile up first.
     */
    private fun retire(picture: Bitmap) {
        scope.launch {
            // It may be about to be shown.
            delay(1000)
            if (picture !in holders) picture.recycle()
        }
    }

    /**
     * Draws or decodes a part of a page, at exactly its size. [keeps] it for
     * later, unlike the many parts seen while zoomed in.
     */
    suspend fun picture(piece: Piece, keeps: Boolean = true): Bitmap? {
        pictures[piece]?.let { return it }
        measure(piece.page)
        val page = pages[piece.page] ?: return null
        val started = System.nanoTime()
        val image = page.image
        val bitmap = if (image == null) attempt(WORKER) { draw(piece, page) } else attempt(DECODER) { decode(piece, page, image) }
        if (bitmap == null) {
            if (!isClosed && keeps) broken[piece.page] = true
            return null
        }
        Log.d("RectoPerf", "page ${piece.page} at ${piece.area.width()}x${piece.area.height()} in ${(System.nanoTime() - started) / 1_000_000} ms")
        if (!isClosed && keeps) pictures.put(piece, bitmap)
        return bitmap
    }

    private suspend fun draw(piece: Piece, page: Page): Bitmap = TARGET.withLock {
        val (width, height) = piece.area.width() to piece.area.height()
        val bytes = width * height * 4
        val buffer = TARGET_MEMORY?.takeIf { it.capacity() >= bytes } ?: ByteBuffer.allocateDirect(bytes).also { TARGET_MEMORY = it }
        buffer.clear().limit(bytes)
        val view = Viewport(piece.width / page.width, piece.area.left, piece.area.top, width.toUInt(), height.toUInt())
        val address = Pointer.nativeValue(Native.getDirectBufferPointer(buffer))
        val drawing = Drawing()
        try {
            coroutineScope {
                // Some pages take many seconds, and are stopped when nobody looks at them any more.
                val watcher = launch(Dispatchers.Default, CoroutineStart.UNDISPATCHED) {
                    try {
                        awaitCancellation()
                    } finally {
                        drawing.stop()
                    }
                }
                book.renderPage(piece.page.toUInt(), view, address.toULong(), bytes.toULong(), drawing)
                watcher.cancel()
            }
        } finally {
            drawing.close()
        }
        val bitmap = createBitmap(width, height)
        bitmap.copyPixelsFromBuffer(buffer)
        bitmap
    }.forScreen()

    private suspend fun decode(piece: Piece, page: Page, image: String): Bitmap? {
        val (width, height) = piece.area.width() to piece.area.height()
        val scale = piece.width / page.width
        if (piece.area.left == 0 && width == piece.width && height >= (page.height * scale).toInt()) {
            return decodeBitmap(book.resource(image), width, height)?.forScreen()
        }
        val decoder = try {
            REGIONS.withLock {
                regions[piece.page] ?: book.resource(image).let { BitmapRegionDecoder.newInstance(it, 0, it.size) }
                    .also { regions.put(piece.page, it) }
            }
        } catch (_: java.io.IOException) {
            // Some formats can only be decoded as a whole.
            val all = decodeBitmap(book.resource(image), piece.width, max(1, (page.height * scale).roundToInt())) ?: return null
            val top = piece.area.top.coerceAtMost(all.height - 1)
            return Bitmap.createBitmap(all, piece.area.left, top, width, height.coerceAtMost(all.height - top)).forScreen()
        }
        val source = Rect(
            (piece.area.left / scale).toInt().coerceIn(0, decoder.width - 1),
            (piece.area.top / scale).toInt().coerceIn(0, decoder.height - 1),
            ceil(piece.area.right / scale).toInt().coerceIn(1, decoder.width),
            ceil(piece.area.bottom / scale).toInt().coerceIn(1, decoder.height),
        )
        val options = BitmapFactory.Options()
        while (source.width() / (options.inSampleSize.coerceAtLeast(1) * 2) >= width) options.inSampleSize = options.inSampleSize.coerceAtLeast(1) * 2
        val part = decoder.decodeRegion(source, options) ?: return null
        return part.scale(width, height).also { if (it !== part) part.recycle() }.forScreen()
    }

    /** Null if the page cannot be read. */
    private suspend fun <T> attempt(dispatcher: kotlinx.coroutines.CoroutineDispatcher, block: suspend () -> T): T? = withContext(dispatcher) {
        ensureActive()
        try {
            block()
        } catch (e: Exception) {
            // The book was closed, or the image is damaged.
            if (e !is BookException && e !is IllegalStateException && e !is java.io.IOException && e !is IllegalArgumentException) throw e
            ensureActive()
            null
        } catch (e: OutOfMemoryError) {
            Log.w("Recto", "no memory for a page", e)
            null
        }
    }

    fun choose(rightToLeft: Boolean) {
        isRightToLeft = rightToLeft
        onDirection(rightToLeft)
    }

    /** Moves one page. Returns false at the first and the last one. */
    fun turn(direction: Int): Boolean {
        if (!hasPage(current + direction)) return false
        scrolledTo(current + direction)
        return true
    }

    fun scrolledTo(page: Int) {
        if (page == current) return
        current = page
        turns++
        isVisiting = false
        if (turns > Reader.PASSING) isAway = false
        if (turns > LEFT_BEHIND) origin = null
        moved()
    }

    /** Set by whoever shows the pages. */
    override var isPaged by mutableStateOf(true)
    override val readingFrom get() = Place(current, 0)

    override fun shows(chapter: Int, from: Int, to: Int) = chapter == current

    override suspend fun prose(chapter: Int): List<Passage> {
        readText(chapter)
        val text = leaves[chapter]?.text.orEmpty()
        return if (text.isEmpty()) emptyList() else listOf(Passage(0, text))
    }

    override fun readOn(place: Place, slide: () -> Boolean) {
        if (isPaged && place.chapter == current + 1) {
            if (!slide()) turn(1)
            return
        }
        scrolledTo(place.chapter)
        if (!isPaged) jumps++
    }

    override fun open(entry: TocEntry) = jump(entry.chapter.toInt())

    override fun follow(link: Link) {
        // The book may be busy drawing a page, which must not hold up the main thread.
        scope.launch {
            attempt(WORKER) { book.resolveLink(link.target) }?.takeIf { !isClosed }?.let {
                jump(it.chapter.toInt())
                isAway = true
            }
        }
    }

    override fun goTo(place: Place) {
        if (!hasPage(place.chapter)) return
        depart()
        isVisiting = true
        current = place.chapter
        jumps++
    }

    override fun goBack() {
        val target = origin ?: return
        origin = null
        isAway = false
        turns = 0
        isVisiting = false
        current = target.chapter.toInt()
        jumps++
        moved()
    }

    override fun seek(fraction: Float) = jump((fraction * count).toInt().coerceIn(0, count - 1))

    private fun jump(page: Int) {
        if (!hasPage(page)) return
        depart()
        isVisiting = false
        current = page
        jumps++
        moved()
    }

    private fun depart() {
        isAway = false
        if (origin == null || turns >= SETTLED) origin = position
        turns = 0
    }

    private fun moved() {
        if (!isVisiting) onMoved(position, progress())
    }

    override fun progress() = progress(current)

    private fun progress(page: Int) = if (page >= count - 1) 1f else page.toFloat() / count

    override fun label(position: Position) = "page ${position.chapter.toInt() + 1}"

    override fun label(progress: Float) = "${(progress * count).toInt().coerceIn(0, count - 1) + 1} of $count"

    override fun title() = chapterTitle(current)

    override fun chapterTitle(chapter: Int) = info.toc.lastOrNull { it.chapter.toInt() <= chapter }?.title.orEmpty()

    /** For search results and notes, where the number says more than the section. */
    fun name(page: Int) = listOf(chapterTitle(page), "page ${page + 1}").filter { it.isNotEmpty() }.joinToString(", ")
        .replaceFirstChar(Char::titlecase)

    override fun text(chapter: Int, from: Int, to: Int): String {
        val text = leaves[chapter]?.text ?: return ""
        return text.substring(from.coerceIn(0, text.length), to.coerceIn(from.coerceIn(0, text.length), text.length))
    }

    override fun annotate(book: Long, chapter: Int, from: Int, to: Int) = Annotation(
        0, book, chapter.toUInt(), from.toUInt(), to.toUInt(), if (from == to) text(chapter, from, from + QUOTE_LENGTH) else text(chapter, from, to),
        normalizer, 0u, "", name(chapter), progress(chapter), System.currentTimeMillis(),
    )

    fun onDrawn() {
        if (drawn) return
        drawn = true
        Log.i("RectoPerf", "first page after ${(System.nanoTime() - startedAt) / 1_000_000} ms")
    }

    override fun close() {
        isClosed = true
        pictures.evictAll()
        // Freed after any drawing that is still running.
        (book as? AutoCloseable)?.let { book -> CLOSER.launch { book.close() } }
    }

    private fun at(page: Int) = Position(page.toUInt(), 0u, "", normalizer)

    companion object {
        private const val QUOTE_LENGTH = 40
        private const val KEPT = 12
        private const val STRIP = 3.5f
        private const val SETTLED = 4
        private const val LEFT_BEHIND = 20

        /** The pages on both sides and a few more. Larger would hardly help, as drawing a page is quick. */
        private val CACHE = (Runtime.getRuntime().maxMemory() / 6).coerceIn(24L shl 20, 36L shl 20).toInt()

        /** PDF pages are drawn one after another anyway. */
        private val WORKER = Dispatchers.IO.limitedParallelism(1)
        private val DECODER = Dispatchers.IO.limitedParallelism(2)
        private val CLOSER = CoroutineScope(WORKER)
        private val REGIONS = Mutex()

        /** Pages are drawn into the same memory again and again. */
        private val TARGET = Mutex()
        private var TARGET_MEMORY: ByteBuffer? = null
    }
}

/** The width at which a page shows all it has. More would only enlarge the pixels of an image. */
fun PageReader.useful(page: Int, width: Int) = if (isComic) width.coerceAtMost(widthOf(page).toInt().coerceAtLeast(1)) else width

/** The whole page at this width. */
fun PageReader.whole(page: Int, width: Int): Piece {
    val height = max(1, (width * proportion(page)).roundToInt())
    return Piece(page, width, Rect(0, 0, width, height))
}
