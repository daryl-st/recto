package io.github.daryl_st.recto.layout

import android.graphics.Typeface
import android.graphics.text.LineBreaker
import android.text.Layout
import android.text.SpannableString
import android.text.Spanned
import android.text.StaticLayout
import android.text.TextPaint
import android.text.style.LeadingMarginSpan
import android.text.style.RelativeSizeSpan
import android.text.style.StrikethroughSpan
import android.text.style.StyleSpan
import android.text.style.SubscriptSpan
import android.text.style.SuperscriptSpan
import android.text.style.TypefaceSpan
import android.text.style.UnderlineSpan
import android.util.Size
import io.github.daryl_st.recto.core.Block
import io.github.daryl_st.recto.core.BlockKind
import io.github.daryl_st.recto.core.Chapter
import java.util.Locale
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** Everything that decides where lines and pages break. */
data class PageFormat(
    val width: Int,
    val height: Int,
    val textSize: Float,
    val density: Float,
    val locale: Locale,
)

/** Breaks a chapter into pages. Runs on a worker thread. */
class Typesetter(private val format: PageFormat, private val imageSize: (String) -> Size?) {
    private val em = format.textSize
    private val ink = Ink()
    private val body = paint(1f, Typeface.SERIF)
    private val mono = paint(0.85f, Typeface.MONOSPACE)
    private val headings = List(6) { level ->
        paint(HEADING_SCALE[level], if (level < 2) Typeface.SERIF else Typeface.create(Typeface.SERIF, Typeface.BOLD))
    }

    /**
     * Calls [onPage] as each page is finished, so the caller can show the one
     * it needs before the rest of the chapter is done. [onPage] returns false
     * to stop.
     */
    fun paginate(index: Int, chapter: Chapter, onPage: (Page) -> Boolean) {
        val items = ArrayList<PageItem>()
        var y = 0
        var pageIndex = 0
        var pageStart = 0
        var previous: BlockKind? = null

        fun close(end: Int): Boolean {
            val page = Page(index, pageIndex++, pageStart, end, items.toList(), ink)
            items.clear()
            y = 0
            pageStart = end
            return onPage(page)
        }

        /** Ends the page before a new block, taking trailing headings along. */
        fun breakBefore(blockStart: Int): Boolean {
            val carried = items.takeLastWhile { it is TextItem && it.isHeading }.filterIsInstance<TextItem>()
            if (carried.isEmpty() || carried.size == items.size || carried.any { it.firstLine > 0 }) {
                return close(blockStart)
            }
            repeat(carried.size) { items.removeAt(items.lastIndex) }
            val more = close(carried.first().blockStart)
            val shift = carried.first().y
            carried.mapTo(items) { it.at(it.y - shift) }
            y = carried.last().let { it.y - shift + it.height } + (em * 0.8f).roundToInt()
            return more
        }

        for (block in chapter.blocks) {
            val start = block.start.toInt()
            val gap = gap(previous, block.kind)
            if (items.isNotEmpty()) y += gap
            when (val kind = block.kind) {
                is BlockKind.Separator -> {
                    if (y + em > format.height && !breakBefore(start)) return
                    val width = format.width / 5
                    items += RuleItem((format.width - width) / 2, y, width)
                    y += 2
                }
                is BlockKind.Image -> {
                    val size = fit(kind.path)
                    if (size != null) {
                        if (y + size.height > format.height && items.isNotEmpty() && !breakBefore(start)) return
                        // A carried heading can leave too little room.
                        if (y + size.height > format.height && items.isNotEmpty() && !close(start)) return
                        items += ImageItem(kind.path, kind.alt, (format.width - size.width) / 2, y, size.width, size.height)
                        y += size.height
                    }
                }
                else -> {
                    val inset = inset(kind)
                    val layout = layout(block, previous, format.width - inset)
                    val marker = (kind as? BlockKind.ListItem)?.marker
                    val isHeading = kind is BlockKind.Heading
                    var line = 0
                    while (line < layout.lineCount) {
                        val end = breakLine(layout, line, format.height - y, items.isEmpty())
                        if (end == line) {
                            val more =
                                if (line == 0) breakBefore(start) else close(start + layout.getLineStart(line))
                            if (!more) return
                            // Carried headings may fill the page by themselves.
                            if (items.isNotEmpty() && breakLine(layout, line, format.height - y, false) == line) {
                                if (!close(start + layout.getLineStart(line))) return
                            }
                            continue
                        }
                        val item = TextItem(
                            layout, line, end, inset, y, start, marker.takeIf { line == 0 }, isHeading,
                        )
                        items += item
                        y += item.height
                        line = end
                        if (line < layout.lineCount && !close(start + layout.getLineStart(line))) return
                    }
                    // The platform leaves line spacing off the last line.
                    val metrics = layout.paint.fontMetricsInt
                    y += ((metrics.descent - metrics.ascent) * (layout.spacingMultiplier - 1)).roundToInt()
                }
            }
            previous = block.kind
        }
        if (items.isNotEmpty()) close(chapter.length.toInt() + 1)
    }

    /** First line that does not fit, avoiding single stranded lines. */
    private fun breakLine(layout: StaticLayout, first: Int, room: Int, pageIsEmpty: Boolean): Int {
        val count = layout.lineCount
        val top = layout.getLineTop(first)
        var end = first
        while (end < count && layout.getLineBottom(end) - top <= room) end++
        if (end == count) return end
        if (count - end == 1 && end - first > 2) end--
        if (first == 0 && end == 1 && !pageIsEmpty) end = 0
        // Always make progress, even if one line is taller than the page.
        return if (pageIsEmpty) max(end, first + 1) else end
    }

    private fun gap(previous: BlockKind?, next: BlockKind): Int {
        fun space(kind: BlockKind, before: Boolean) = when (kind) {
            is BlockKind.Heading -> if (before) 1.8f else 0.9f
            is BlockKind.Image, is BlockKind.Separator -> 1.1f
            is BlockKind.Quote, is BlockKind.Preformatted -> 0.7f
            is BlockKind.ListItem -> 0.35f
            is BlockKind.Paragraph -> 0f
        }
        if (previous == null) return 0
        if (previous is BlockKind.Quote && next is BlockKind.Quote) return (em * 0.3f).roundToInt()
        return (em * max(space(previous, false), space(next, true))).roundToInt()
    }

    private fun inset(kind: BlockKind) = when (kind) {
        is BlockKind.ListItem -> (em * (0.4f + 1.2f * min(kind.depth.toInt(), 4))).roundToInt()
        is BlockKind.Quote -> (em * 1.2f).roundToInt()
        else -> 0
    }

    private fun layout(block: Block, previous: BlockKind?, width: Int): StaticLayout {
        val kind = block.kind
        val paint = when (kind) {
            is BlockKind.Heading -> headings[kind.level.toInt().coerceIn(1, 6) - 1]
            is BlockKind.Preformatted -> mono
            else -> body
        }
        val flows = kind is BlockKind.Paragraph || kind is BlockKind.Quote || kind is BlockKind.ListItem
        return StaticLayout.Builder.obtain(styled(block, previous), 0, block.text.length, paint, max(width, 1))
            .setAlignment(Layout.Alignment.ALIGN_NORMAL)
            .setIncludePad(false)
            .setLineSpacing(0f, if (kind is BlockKind.Heading) 1.15f else 1.42f)
            .setBreakStrategy(if (flows) LineBreaker.BREAK_STRATEGY_HIGH_QUALITY else LineBreaker.BREAK_STRATEGY_SIMPLE)
            .setHyphenationFrequency(
                if (flows) Layout.HYPHENATION_FREQUENCY_NORMAL else Layout.HYPHENATION_FREQUENCY_NONE,
            )
            .setJustificationMode(
                if (flows) LineBreaker.JUSTIFICATION_MODE_INTER_WORD else LineBreaker.JUSTIFICATION_MODE_NONE,
            )
            .build()
    }

    private fun styled(block: Block, previous: BlockKind?): CharSequence {
        // Like a printed book: indent a paragraph only when it follows another.
        val indent = block.kind is BlockKind.Paragraph && previous is BlockKind.Paragraph
        if (!indent && block.spans.isEmpty()) return block.text
        val text = SpannableString(block.text)
        if (indent) {
            text.setSpan(
                LeadingMarginSpan.Standard((em * 1.3f).roundToInt(), 0), 0, text.length, Spanned.SPAN_INCLUSIVE_EXCLUSIVE,
            )
        }
        for (span in block.spans) {
            fun add(what: Any) =
                text.setSpan(what, span.start.toInt(), span.end.toInt(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            val style = span.style.toInt()
            val face = (if (style and 1 != 0) Typeface.BOLD else 0) or (if (style and 2 != 0) Typeface.ITALIC else 0)
            if (face != 0) add(StyleSpan(face))
            if (style and 4 != 0) add(UnderlineSpan())
            if (style and 8 != 0) add(StrikethroughSpan())
            if (style and 16 != 0) add(SuperscriptSpan())
            if (style and 32 != 0) add(SubscriptSpan())
            if (style and 48 != 0) add(RelativeSizeSpan(0.7f))
            if (style and 64 != 0) add(TypefaceSpan("monospace"))
            span.link?.let { add(LinkSpan(it, ink)) }
        }
        return text
    }

    private fun fit(path: String): Size? {
        val natural = imageSize(path) ?: return null
        val width = natural.width * format.density
        val height = natural.height * format.density
        val scale = min(1f, min(format.width / width, format.height / height))
        return Size(max(1, (width * scale).toInt()), max(1, (height * scale).toInt()))
    }

    private fun paint(scale: Float, face: Typeface) = TextPaint(TextPaint.ANTI_ALIAS_FLAG or TextPaint.SUBPIXEL_TEXT_FLAG).apply {
        textSize = em * scale
        typeface = face
        textLocale = format.locale
    }

    private companion object {
        val HEADING_SCALE = floatArrayOf(1.65f, 1.4f, 1.15f, 1.05f, 1f, 1f)
    }
}
