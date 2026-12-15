package com.ryuk.recto.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Log
import android.util.LruCache
import android.util.Size
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.ryuk.recto.core.Annotation
import com.ryuk.recto.core.BookInfo
import com.ryuk.recto.core.BookInterface
import com.ryuk.recto.core.Chapter
import com.ryuk.recto.core.Position
import com.ryuk.recto.core.TocEntry
import com.ryuk.recto.layout.ImageItem
import com.ryuk.recto.layout.Link
import com.ryuk.recto.layout.Page
import com.ryuk.recto.layout.PageFormat
import com.ryuk.recto.layout.Stretch
import com.ryuk.recto.layout.Typesetter
import com.ryuk.recto.layout.decodeBitmap
import com.ryuk.recto.layout.decodeLarge
import com.ryuk.recto.layout.forScreen
import com.ryuk.recto.speech.Passage
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A place in a book, as saved with annotations and search results. */
data class Place(val chapter: Int, val offset: Int)

/**
 * The pages of one chapter. Layout starts at the place being read: [after]
 * fills first, then [before], which is null until it is known.
 */
private class Section(val chapter: Chapter, val before: List<Page>?, val after: List<Page>, val afterDone: Boolean) {
    val pages = before.orEmpty() + after
    val done get() = afterDone && before != null
}

/**
 * One open book with flowing text. State is read and changed on the main thread; parsing and
 * layout run on one worker, whatever is on screen first.
 */
class Reader(
    private val book: BookInterface,
    override val info: BookInfo,
    start: Position,
    private val normalizer: UInt,
    private val scope: CoroutineScope,
    private val startedAt: Long = System.nanoTime(),
    private val worker: CoroutineDispatcher = LAYOUT,
    /** A place to open at instead, such as a search result. */
    goal: Place? = null,
    private val onMoved: (Position, Float) -> Unit,
) : OpenBook {
    override val hasText get() = true
    override val here: Stretch? get() = current

    private val weights = info.chapterWeights.map { it.toLong().coerceAtLeast(1) }
    private val before = weights.runningFold(0L, Long::plus)
    private val imageSizes = ConcurrentHashMap<String, Size>()
    private val chapters = ConcurrentHashMap<Int, Chapter>()
    private val pictures = object : LruCache<Triple<String, Int, Int>, Bitmap>(PICTURE_CACHE) {
        override fun sizeOf(key: Triple<String, Int, Int>, value: Bitmap) = value.allocationByteCount
    }

    private var format: PageFormat? = null
    private var typesetter: Typesetter? = null
    private var sections by mutableStateOf(emptyMap<Int, Section>())
    private var loading: Job? = null
    private var drawn = false

    private val resting = start.copy(chapter = start.chapter.coerceIn(0u, weights.lastIndex.toUInt()))

    /** Set while [position] comes from another version of the normalizer. */
    private var outdated = resting.isOutdated

    override var position by mutableStateOf(resting)
        private set

    /** Where reading stopped for a jump elsewhere, to return to. */
    override var origin by mutableStateOf<Position?>(null)
        private set

    override var isAway by mutableStateOf(false)
        private set

    /** The footnote shown over the page. */
    var note by mutableStateOf<Footnote?>(null)
        private set

    /** Pages turned since the last jump, or since opening. */
    private var turns = 0

    /** Looking something up must not lose the reading place, so it is kept until a page is turned. */
    private var isVisiting = false

    /** Set until a [goal] given at the start has been shown. */
    private var approaches = goal != null

    /** The page being read, or the tile at the top of the screen. */
    var current by mutableStateOf<Page?>(null)
        private set
    override var failed by mutableStateOf(false)
        private set

    /** Changes when the reader jumps, and scrolling must start over there. */
    override var jumps by mutableIntStateOf(0)
        private set

    val previous get() = neighbor(-1)
    val next get() = neighbor(1)

    /** Everything laid out around the current page, without holes. */
    val tiles: List<Page>
        get() {
            val here = current?.chapter ?: return emptyList()
            val middle = sections[here] ?: return emptyList()
            val out = ArrayList(middle.pages)
            if (middle.before != null) {
                sections[reach(here, -1)]?.takeIf { it.done }?.let { out.addAll(0, it.pages) }
            }
            if (middle.afterDone) sections[reach(here, 1)]?.takeIf { it.before != null }?.let { out += it.after }
            return out
        }

    init {
        if (goal != null && goal.chapter in weights.indices) {
            if (resting.chapter > 0u || resting.offset > 0u) origin = resting
            isVisiting = true
            outdated = false
            position = at(goal.chapter, goal.offset)
        }
    }

    fun setFormat(value: PageFormat) {
        if (value == format) return
        format = value
        typesetter = Typesetter(value, ::imageSize)
        show(position, early = approaches)
    }

    /** Moves one page. Returns false when there is none, or it is not ready. */
    fun turn(direction: Int): Boolean {
        val page = neighbor(direction) ?: return false
        current = page
        onTurned()
        moved(page.chapter, page.start)
        load()
        return true
    }

    /** Called while scrolling with the line at the top of the screen. */
    fun scrolledTo(page: Page, y: Int) {
        val turned = page !== current
        current = page
        if (turned) onTurned()
        val offset = page.offsetAt(y)
        if (position.chapter.toInt() != page.chapter || position.offset.toInt() != offset) moved(page.chapter, offset)
        if (turned) load()
    }

    override val isPaged get() = format?.continuous != true
    override val readingFrom get() = current.let { page ->
        if (isPaged && page != null) Place(page.chapter, page.start) else Place(position.chapter.toInt(), position.offset.toInt())
    }

    override fun shows(chapter: Int, from: Int, to: Int) = current?.let { it.chapter == chapter && from < it.end && to > it.start } == true

    override suspend fun prose(chapter: Int): List<Passage> = withContext(worker) { chapterAt(chapter) }?.blocks.orEmpty().map { block ->
        val text = StringBuilder(block.text)
        for (span in block.spans) {
            // Nobody wants to hear the numbers of footnotes.
            val (from, to) = span.start.toInt() to span.end.toInt()
            if (span.link != null && NOTE.matches(block.text.substring(from, to))) for (i in from until to) text[i] = ' '
        }
        Passage(block.start.toInt(), text.toString())
    }

    override fun readOn(place: Place, slide: () -> Boolean) {
        val after = next
        if (isPaged && after != null && after.chapter == place.chapter && place.offset in after.start until after.end) {
            if (!slide()) turn(1)
            return
        }
        val page = sections[place.chapter]?.pages?.firstOrNull { place.offset in it.start until it.end }
            ?: return show(at(place.chapter, place.offset))
        if (page !== current) onTurned()
        current = page
        moved(page.chapter, if (isPaged) page.start else place.offset)
        load()
    }

    override fun open(entry: TocEntry) = jump(entry.chapter.toInt(), entry.anchor)

    /** Shows a footnote over the page, and goes anywhere else. */
    override fun follow(link: Link) {
        val format = format ?: return
        scope.launch {
            val found = withContext(worker) {
                runCatching { book.note(link.target, link.label) }.getOrNull()?.let { note ->
                    val small = format.copy(textSize = format.textSize * 0.94f, continuous = true)
                    val start = note.text.blocks.first().start.toInt()
                    Typesetter(small, ::imageSize).pages(note.chapter.toInt(), note.text, start).toList()
                }
            }
            if (found.isNullOrEmpty()) visit(link) else note = Footnote(link, found)
        }
    }

    /** Goes where a link leads, even if that is a footnote. */
    fun visit(link: Link) {
        scope.launch {
            val target = withContext(worker) { runCatching { book.resolveLink(link.target) }.getOrNull() } ?: return@launch
            jump(target.chapter.toInt(), target.anchor, isLink = true)
        }
    }

    fun closeNote() {
        note = null
    }

    /** Shows a place, with some of the text before it. */
    override fun goTo(place: Place) {
        if (place.chapter !in weights.indices) return
        depart()
        isVisiting = true
        val page = sections[place.chapter]?.pages?.firstOrNull { place.offset in it.start until it.end }
        if (page != null && format?.continuous != true) {
            current = page
            moved(page.chapter, page.start)
            load()
            return
        }
        show(at(place.chapter, place.offset), early = true)
    }

    /** Goes back to where reading stopped. */
    override fun goBack() {
        val target = origin ?: return
        origin = null
        isAway = false
        turns = 0
        isVisiting = false
        outdated = target.isOutdated
        position = target
        show(target)
    }

    /** The start of the paragraph if it is near, or else a few lines before [offset]. */
    private fun contextOf(chapter: Chapter, offset: Int): Int {
        val block = chapter.blocks.lastOrNull { it.start.toInt() <= offset } ?: return offset
        val start = block.start.toInt()
        if (offset - start <= NEAR) return start
        val space = block.text.indexOf(' ', (offset - start - NEAR / 2).coerceAtMost(block.text.length))
        return if (space < 0) offset else (start + space + 1).coerceAtMost(offset)
    }

    /** Called before a jump. Several in a row lead back to the first place. */
    private fun depart() {
        isAway = false
        if (origin == null || turns >= SETTLED) origin = position
        turns = 0
    }

    private fun onTurned() {
        turns++
        isVisiting = false
        if (turns > PASSING) isAway = false
        // Someone who reads on has moved there for good.
        if (turns > LEFT_BEHIND) origin = null
    }

    override fun seek(fraction: Float) {
        depart()
        isVisiting = false
        val target = (fraction.coerceIn(0f, 1f) * before.last()).toLong().coerceAtMost(before.last() - 1)
        val chapter = before.indexOfLast { it <= target }.coerceIn(weights.indices)
        val inside = (target - before[chapter]).toFloat() / weights[chapter]
        scope.launch {
            val length = withContext(worker) { chapterAt(chapter)?.length?.toInt() } ?: return@launch
            show(at(chapter, (inside * length).toInt()))
        }
    }

    /** Pages after this one in its chapter, or null while they are still being counted. */
    fun pagesLeft(page: Page): Int? {
        val section = sections[page.chapter]?.takeIf { it.done } ?: return null
        val index = section.pages.indexOfFirst { it === page }
        return if (index < 0) null else section.pages.size - 1 - index
    }

    /** Progress at the start of a page, from 0 to 1. */
    fun progress(page: Page): Float {
        val length = lengthOf(page.chapter)
        // The last page reads as finished.
        val atEnd = page.chapter == weights.lastIndex && page.end > length
        return progress(page.chapter, if (atEnd) length else page.start)
    }

    override fun progress(): Float = current?.let { page ->
        if (format?.continuous == true) progress(position.chapter.toInt(), position.offset.toInt()) else progress(page)
    } ?: 0f

    override fun label(position: Position) = percent(progress(position.chapter.toInt(), position.offset.toInt()))

    override fun label(progress: Float) = percent(progress)

    override fun title() = current?.let(::title).orEmpty()

    /** Title of the section that contains the page. */
    fun title(page: Page) = title(page.chapter, page.end)

    /** Title of the last section that starts before [until]. */
    fun title(chapter: Int, until: Int): String {
        val anchors = chapters[chapter]?.anchors.orEmpty()
        return info.toc.lastOrNull { entry ->
            val other = entry.chapter.toInt()
            other < chapter || other == chapter &&
                (entry.anchor == null || anchors.any { it.id == entry.anchor && it.offset.toInt() < until })
        }?.title.orEmpty()
    }

    override fun chapterTitle(chapter: Int) =
        (info.toc.firstOrNull { it.chapter.toInt() == chapter } ?: info.toc.lastOrNull { it.chapter.toInt() < chapter })?.title.orEmpty()

    override fun text(chapter: Int, from: Int, to: Int): String {
        val blocks = chapters[chapter]?.blocks ?: return ""
        val out = StringBuilder()
        for (i in blocks.indexOfLast { it.start.toInt() <= from }.coerceAtLeast(0)..blocks.lastIndex) {
            val block = blocks[i]
            val start = block.start.toInt()
            if (start >= to) break
            if (out.isNotEmpty()) out.append('\n')
            val length = block.text.length
            out.append(block.text, (from - start).coerceIn(0, length), (to - start).coerceIn(0, length))
        }
        return out.toString()
    }

    override fun annotate(book: Long, chapter: Int, from: Int, to: Int) = Annotation(
        0, book, chapter.toUInt(), from.toUInt(), to.toUInt(),
        if (from == to) quote(chapter, from) else text(chapter, from, to), normalizer, 0u, "",
        title(chapter, from + 1), progress(chapter, from), System.currentTimeMillis(),
    )

    /** Pictures of these pages that are ready to draw. */
    fun ready(images: List<ImageItem>): Map<ImageItem, Bitmap> =
        images.mapNotNull { image -> pictures[image.key]?.let { image to it } }.toMap()

    /** Decodes to exactly the size on the page, so drawing copies pixels. */
    suspend fun picture(image: ImageItem): Bitmap? = pictures[image.key] ?: withContext(DECODER) {
        val bytes = runCatching { book.resource(image.path) }.getOrNull() ?: return@withContext null
        decodeBitmap(bytes, image.width, image.height)?.forScreen()
    }?.also { pictures.put(image.key, it) }

    /** As detailed as the book has it, for a closer look. Not kept. */
    suspend fun largePicture(image: ImageItem): Bitmap? = withContext(DECODER) {
        runCatching { book.resource(image.path) }.getOrNull()?.let(::decodeLarge)?.forScreen()
    }

    private val ImageItem.key get() = Triple(path, width, height)

    /** Called from the first draw, to measure the time from tap to text. */
    fun onDrawn() {
        if (drawn) return
        drawn = true
        Log.i("RectoPerf", "first page after ${(System.nanoTime() - startedAt) / 1_000_000} ms")
    }

    override fun trim(hard: Boolean) = pictures.trimToSize(if (hard) 0 else pictures.size() / 2)

    override fun close() {
        loading?.cancel()
        // Freed after any layout that is still running.
        (book as? AutoCloseable)?.let { WORKER.execute(it::close) }
    }

    private fun jump(chapter: Int, anchor: String?, isLink: Boolean = false) {
        if (chapter !in weights.indices) return
        depart()
        isAway = isLink
        isVisiting = false
        if (anchor == null) return show(at(chapter, 0))
        scope.launch {
            val anchors = withContext(worker) { chapterAt(chapter)?.anchors }.orEmpty()
            show(at(chapter, anchors.firstOrNull { it.id == anchor }?.offset?.toInt() ?: 0))
        }
    }

    private val Position.isOutdated get() = normalizer != this@Reader.normalizer && quote.isNotEmpty()

    private fun at(chapter: Int, offset: Int) = Position(chapter.toUInt(), offset.toUInt(), "", normalizer)

    /** [early] starts the page somewhat before the place. */
    private fun show(target: Position, early: Boolean = false) {
        val typesetter = typesetter ?: return
        loading?.cancel()
        val asked = System.nanoTime()
        loading = scope.launch {
            var place = target
            if (outdated && target == position) {
                val found = withContext(worker) { runCatching { book.relocate(target) }.getOrNull() }
                place = at(target.chapter.toInt(), (found ?: target.offset).toInt())
            }
            outdated = false
            if (early) {
                val chapter = withContext(worker) { chapterAt(target.chapter.toInt()) }
                if (chapter != null) place = at(target.chapter.toInt(), contextOf(chapter, target.offset.toInt()))
                approaches = false
            }
            position = place
            var chapter = place.chapter.toInt()
            var offset = place.offset.toInt()
            var first = true
            // Skip chapters without content, such as a cover with no image.
            while (chapter in weights.indices && !layOut(typesetter, chapter, offset) { page ->
                    if (first) {
                        first = false
                        current = page
                        Log.i("RectoPerf", "place ready after ${(System.nanoTime() - asked) / 1_000_000} ms")
                        jumps++
                        moved(chapter, if (offset in page.start until page.end) offset else page.start)
                    }
                }
            ) {
                chapter++
                offset = 0
            }
            if (current == null) failed = true
            extend(typesetter)
        }
    }

    /**
     * Lays out a chapter outward from [from] and publishes as it goes.
     * [onFirst] gets the page that contains the place, once it can be shown.
     */
    private suspend fun layOut(typesetter: Typesetter, index: Int, from: Int, onFirst: (Page) -> Unit = {}): Boolean {
        val chapter = withContext(worker) { chapterAt(index) } ?: return false
        val started = System.nanoTime()
        // Past the end, or on a block that shows nothing: use the end.
        val start = from.coerceAtMost((chapter.length.toInt() - 1).coerceAtLeast(0))
        val pages = typesetter.pages(index, chapter, from = start).iterator()
        val after = ArrayList<Page>()
        // The second page must be ready too, or the first turn would stall.
        var batch = 2
        do {
            val more = withContext(worker) {
                var count = 0
                while (count < batch && pages.hasNext()) {
                    after += pages.next()
                    count++
                }
                pages.hasNext()
            }
            if (batch == 2 || !more) {
                val known = if (start == 0) emptyList<Page>() else null
                publish(index, Section(chapter, known, after.toList(), !more), after.firstOrNull(), onFirst)
            }
            batch = 24
        } while (more)
        if (start > 0) {
            val earlier = withContext(worker) { typesetter.pages(index, chapter, until = after.firstOrNull()?.start ?: start).toList() }
            publish(index, Section(chapter, earlier, after.toList(), true), after.firstOrNull() ?: earlier.lastOrNull(), onFirst)
        }
        Log.d("RectoPerf", "chapter $index from $start: ${sections[index]?.pages?.size} pages in ${(System.nanoTime() - started) / 1_000_000} ms")
        return sections[index]?.pages?.isNotEmpty() == true
    }

    private fun publish(index: Int, section: Section, first: Page?, onFirst: (Page) -> Unit) {
        // A new layout replaces everything from the old one at once.
        val outdated = sections.values.any { old -> old.pages.firstOrNull()?.let { it.format !== format } == true }
        sections = if (outdated) mapOf(index to section) else sections + (index to section)
        first?.let(onFirst)
    }

    /** Makes sure the chapters around the current page are ready. */
    private fun load() {
        val typesetter = typesetter ?: return
        val here = current?.chapter ?: return
        if (loading?.isActive == true) return
        if (missing(here, 1) == null && missing(here, -1) == null) return
        loading = scope.launch { extend(typesetter) }
    }

    private suspend fun extend(typesetter: Typesetter) {
        while (true) {
            val here = current?.chapter ?: return
            val missing = missing(here, 1) ?: missing(here, -1) ?: break
            if (!layOut(typesetter, missing, 0) && sections[missing] == null) {
                // Unreadable chapter: treat it as empty and move on.
                sections = sections + (missing to Section(Chapter(emptyList(), emptyList(), 0u), emptyList(), emptyList(), true))
            }
        }
        val here = current?.chapter ?: return
        val keep = reach(here, -1)..reach(here, 1)
        sections = sections.filterKeys { it in keep }
        chapters.keys.retainAll { it in keep }
    }

    /** The nearest chapter with pages in that direction, or the first unknown. */
    private fun reach(chapter: Int, direction: Int): Int {
        var c = chapter + direction
        while (c in weights.indices && sections[c]?.let { it.done && it.pages.isEmpty() } == true) c += direction
        return c
    }

    private fun missing(chapter: Int, direction: Int) =
        reach(chapter, direction).takeIf { it in weights.indices && sections[it] == null }

    private fun neighbor(direction: Int): Page? {
        val page = current ?: return null
        val here = sections[page.chapter] ?: return null
        val index = here.pages.indexOfFirst { it === page }
        if (index < 0) return null
        here.pages.getOrNull(index + direction)?.let { return it }
        if (if (direction > 0) !here.afterDone else here.before == null) return null
        val there = sections[reach(page.chapter, direction)] ?: return null
        return when {
            direction > 0 -> there.pages.firstOrNull().takeIf { there.before != null }
            else -> there.pages.lastOrNull().takeIf { there.afterDone }
        }
    }

    private fun moved(chapter: Int, offset: Int) {
        position = Position(chapter.toUInt(), offset.toUInt(), quote(chapter, offset), normalizer)
        if (!isVisiting) onMoved(position, progress())
    }

    /** The normalized text at a place. */
    private fun quote(chapter: Int, offset: Int): String {
        val blocks = chapters[chapter]?.blocks ?: return ""
        val out = StringBuilder()
        for (i in blocks.indexOfLast { it.start.toInt() <= offset }.coerceAtLeast(0)..blocks.lastIndex) {
            val block = blocks[i]
            if (out.isNotEmpty()) out.append('\n')
            out.append(block.text, (offset - block.start.toInt()).coerceIn(0, block.text.length), block.text.length)
            if (out.length >= QUOTE_LENGTH) break
        }
        return out.take(QUOTE_LENGTH).toString()
    }

    private fun lengthOf(chapter: Int) = chapters[chapter]?.length?.toInt()?.coerceAtLeast(1) ?: 1

    private fun progress(chapter: Int, offset: Int): Float {
        val inside = (offset.toFloat() / lengthOf(chapter)).coerceIn(0f, 1f)
        return (before[chapter] + weights[chapter] * inside) / before.last()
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
        private const val QUOTE_LENGTH = 40
        private val NOTE = Regex("""\s*[\[(]?(\d{1,4}|[*†‡§]+)[])]?\s*""")

        /** Characters that surely fit on one page before a place. */
        private const val NEAR = 240

        /** Turns after which a place counts as being read. */
        private const val SETTLED = 4
        private const val LEFT_BEHIND = 20

        /** Turns after which a followed link was no short visit. */
        const val PASSING = 2

        /** About four full pages on a large screen. */
        private const val PICTURE_CACHE = 40 * 1024 * 1024
        private val DECODER = Dispatchers.IO.limitedParallelism(2)
        private val WORKER = Executors.newSingleThreadExecutor { Thread(it, "recto-layout") }
        private val LAYOUT = WORKER.asCoroutineDispatcher()
    }
}
