package com.ryuk.recto.layout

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
import com.ryuk.recto.core.Align
import com.ryuk.recto.core.Block
import com.ryuk.recto.core.BlockKind
import com.ryuk.recto.core.Chapter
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
    val typeface: Typeface = Typeface.SERIF,
    val lineSpacing: Float = 1.42f,
    /** Follow the book's alignment, indents and spacing. */
    val bookStyle: Boolean = true,
    /** Tiles that join without a visible seam, instead of pages. */
    val continuous: Boolean = false,
    /** Off leaves the right edge ragged, unless the book centers or aligns text itself. */
    val justify: Boolean = true,
)

/** Breaks chapters into pages. Used from one worker thread. */
class Typesetter(private val format: PageFormat, private val imageSize: (String) -> Size?) {
    private val em = format.textSize
    private val ink = Ink()
    private val body = paint(1f, format.typeface)
    private val mono = paint(0.85f, Typeface.MONOSPACE)

    /** Fonts differ in built-in height; this gives them all the same spacing. */
    private val evenness = (paint(1f, Typeface.SERIF).lineHeight() / body.lineHeight()).takeIf { it in 0.3f..3f } ?: 1f
    private val scaled = HashMap<Pair<Float, Boolean>, TextPaint>()

    /**
     * Lays out the text from [from] up to [until], one page at a time as the
     * caller asks for them. Starting at the place someone is reading makes it
     * appear at once, however long the chapter is; what comes before is laid
     * out separately and ends exactly where that page starts.
     */
    fun pages(index: Int, chapter: Chapter, from: Int = 0, until: Int = Int.MAX_VALUE): Sequence<Page> = sequence {
        val run = Run(index, from)
        val first = chapter.blocks.indexOfLast { it.start.toInt() <= from }.coerceAtLeast(0)
        for (i in first until chapter.blocks.size) {
            val block = chapter.blocks[i]
            if (block.start.toInt() >= until) break
            val previous = chapter.blocks.getOrNull(i - 1)
            if (run.items.isNotEmpty()) run.y += gap(previous, block)
            if (format.bookStyle && block.style.pageBreak && !format.continuous && run.items.isNotEmpty()) {
                yield(run.close(block.start.toInt()))
            }
            when (val kind = block.kind) {
                is BlockKind.Separator -> {
                    if (run.y + em > format.height && run.items.isNotEmpty()) yield(run.breakBefore(block))
                    val width = format.width / 5
                    run.items += RuleItem((format.width - width) / 2, run.y, width)
                    run.y += 2
                }
                is BlockKind.Image -> {
                    val size = fit(kind.path) ?: continue
                    // Twice, as a heading carried along can leave too little room.
                    if (run.y + size.height > format.height && run.items.isNotEmpty()) yield(run.breakBefore(block))
                    if (run.y + size.height > format.height && run.items.isNotEmpty()) yield(run.close(block.start.toInt()))
                    run.items += ImageItem(kind.path, kind.alt, (format.width - size.width) / 2, run.y, size.width, size.height)
                    run.y += size.height
                }
                else -> text(run, block, previous, from, until)
            }
        }
        val end = min(until, chapter.length.toInt() + 1)
        if (run.items.isNotEmpty()) {
            if (format.continuous && until > chapter.length.toInt()) run.y += (em * 4).roundToInt()
            yield(run.close(end))
        }
    }

    /** The page being filled. */
    private inner class Run(val chapter: Int, var start: Int) {
        val items = ArrayList<PageItem>()
        var y = 0

        fun close(end: Int): Page {
            val page = Page(chapter, start, end, items.toList(), y, format, ink)
            items.clear()
            y = 0
            start = end
            return page
        }

        /** Ends the page before a new block, taking trailing headings along. */
        fun breakBefore(block: Block): Page {
            val carried = items.takeLastWhile { it is TextItem && it.isHeading }.filterIsInstance<TextItem>()
            if (carried.isEmpty() || carried.size == items.size || carried.any { it.firstLine > 0 }) {
                return close(block.start.toInt())
            }
            repeat(carried.size) { items.removeAt(items.lastIndex) }
            val end = y
            val shift = carried.first().y
            y = shift
            val page = close(carried.first().blockStart)
            carried.mapTo(items) { it.at(it.y - shift) }
            y = end - shift
            return page
        }
    }

    private suspend fun SequenceScope<Page>.text(run: Run, block: Block, previous: Block?, from: Int, until: Int) {
        val start = block.start.toInt()
        val kind = block.kind
        val (left, right) = insets(block)
        val layout = layout(block, previous, format.width - left - right)
        val marker = (kind as? BlockKind.ListItem)?.marker
        var line = if (from > start) layout.getLineForOffset(from - start) else 0
        val stop = if (until - start < block.text.length) layout.getLineForOffset(until - start) else layout.lineCount
        while (line < stop) {
            val end = breakLine(layout, line, stop, format.height - run.y, run.items.isEmpty())
            if (end == line) {
                yield(if (line == 0) run.breakBefore(block) else run.close(start + layout.getLineStart(line)))
                // Carried headings may fill the page by themselves.
                if (run.items.isNotEmpty() && breakLine(layout, line, stop, format.height - run.y, false) == line) {
                    yield(run.close(start + layout.getLineStart(line)))
                }
                continue
            }
            val item = TextItem(
                layout, line, end, left, run.y, start, marker.takeIf { line == 0 }, kind is BlockKind.Heading, justifies(block),
            )
            run.items += item
            run.y += item.height
            line = end
            if (line < stop) yield(run.close(start + layout.getLineStart(line)))
        }
        // The platform leaves line spacing off the last line.
        if (line == layout.lineCount) {
            run.y += (layout.paint.lineHeight() * (layout.spacingMultiplier - 1)).roundToInt().coerceAtLeast(0)
        }
    }

    /** First line that does not fit, avoiding single stranded lines. */
    private fun breakLine(layout: StaticLayout, first: Int, stop: Int, room: Int, pageIsEmpty: Boolean): Int {
        val top = layout.getLineTop(first)
        var end = first
        while (end < stop && layout.getLineBottom(end) - top <= room) end++
        if (end < stop && !format.continuous) {
            if (stop - end == 1 && end - first > 2) end--
            if (first == 0 && end == 1 && !pageIsEmpty) end = 0
        }
        // Always make progress, even if one line is taller than the page.
        return if (pageIsEmpty) max(end, first + 1) else end
    }

    private fun gap(previous: Block?, next: Block): Int {
        if (previous == null) return 0
        val below = previous.style.bottom.takeIf { format.bookStyle }
        val above = next.style.top.takeIf { format.bookStyle }
        val space = if (below != null || above != null) {
            max(below ?: 0f, above ?: 0f)
        } else if (previous.kind is BlockKind.Quote && next.kind is BlockKind.Quote) {
            0.3f
        } else {
            max(space(previous.kind, false), space(next.kind, true))
        }
        return (em * space).roundToInt()
    }

    private fun space(kind: BlockKind, before: Boolean) = when (kind) {
        is BlockKind.Heading -> if (before) 1.8f else 0.9f
        is BlockKind.Image, is BlockKind.Separator -> 1.1f
        is BlockKind.Quote, is BlockKind.Preformatted -> 0.7f
        is BlockKind.ListItem -> 0.35f
        is BlockKind.Paragraph -> 0f
    }

    /** Left and right, never taking more than half the width. */
    private fun insets(block: Block): Pair<Int, Int> {
        val kind = block.kind
        var left = when (kind) {
            is BlockKind.ListItem -> 0.4f + 1.2f * min(kind.depth.toInt(), 4)
            is BlockKind.Quote -> 1.2f
            else -> 0f
        }
        var right = 0f
        if (format.bookStyle) {
            // A list needs room for its marker whatever the book says.
            left = if (kind is BlockKind.Quote && block.style.left > 0) block.style.left else left + block.style.left
            right = block.style.right
        }
        val widest = format.width * 0.25f
        return min(left * em, widest).roundToInt() to min(right * em, widest).roundToInt()
    }

    private fun layout(block: Block, previous: Block?, width: Int): StaticLayout {
        val kind = block.kind
        val align = block.style.align.takeIf { format.bookStyle }
        val paint = when (kind) {
            is BlockKind.Heading -> {
                val level = kind.level.toInt().coerceIn(1, 6) - 1
                paintFor(HEADING_SCALE[level], bold = level >= 2)
            }
            is BlockKind.Preformatted -> mono
            else -> if (format.bookStyle && block.style.scale != 1f) paintFor(block.style.scale.coerceIn(0.7f, 2f), false) else body
        }
        val flows = kind.flows
        val justify = justifies(block)
        return StaticLayout.Builder.obtain(styled(block, previous), 0, block.text.length, paint, max(width, 1))
            .setAlignment(
                when (align) {
                    Align.CENTER -> Layout.Alignment.ALIGN_CENTER
                    Align.END -> Layout.Alignment.ALIGN_OPPOSITE
                    else -> Layout.Alignment.ALIGN_NORMAL
                },
            )
            .setIncludePad(false)
            .setLineSpacing(0f, (if (kind is BlockKind.Heading) 1.15f else format.lineSpacing) * if (paint === mono) 1f else evenness)
            .setBreakStrategy(if (flows) LineBreaker.BREAK_STRATEGY_HIGH_QUALITY else LineBreaker.BREAK_STRATEGY_SIMPLE)
            .setHyphenationFrequency(
                // Justified lines leave wide gaps unless long words may break more often.
                if (justify) Layout.HYPHENATION_FREQUENCY_FULL else Layout.HYPHENATION_FREQUENCY_NONE,
            )
            .setJustificationMode(
                if (justify) LineBreaker.JUSTIFICATION_MODE_INTER_WORD else LineBreaker.JUSTIFICATION_MODE_NONE,
            )
            .build()
    }

    private val BlockKind.flows get() = this is BlockKind.Paragraph || this is BlockKind.Quote || this is BlockKind.ListItem

    private fun justifies(block: Block): Boolean {
        val align = block.style.align.takeIf { format.bookStyle }
        return format.justify && block.kind.flows && (align == null || align == Align.JUSTIFY)
    }

    /** First-line indent in em. */
    private fun indent(block: Block, previous: Block?): Float {
        if (block.kind !is BlockKind.Paragraph) return 0f
        if (format.bookStyle) {
            val style = block.style
            if (style.align == Align.CENTER || style.align == Align.END) return 0f
            style.indent?.let { return it.coerceIn(0f, 4f) }
            // Paragraphs set apart by space need no indent.
            if ((style.top ?: 0f) > 0.3f || (style.bottom ?: 0f) > 0.3f) return 0f
        }
        // Like a printed book: indent a paragraph only when it follows another.
        return if (previous?.kind is BlockKind.Paragraph) 1.3f else 0f
    }

    private fun styled(block: Block, previous: Block?): CharSequence {
        val indent = (indent(block, previous) * em).roundToInt()
        if (indent == 0 && block.spans.isEmpty()) return block.text
        val text = SpannableString(block.text)
        if (indent > 0) {
            text.setSpan(LeadingMarginSpan.Standard(indent, 0), 0, text.length, Spanned.SPAN_INCLUSIVE_EXCLUSIVE)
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
            if (style and 128 != 0) add(SmallCapsSpan())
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

    private fun paintFor(scale: Float, bold: Boolean) = scaled.getOrPut(scale to bold) {
        paint(scale, if (bold) Typeface.create(format.typeface, Typeface.BOLD) else format.typeface)
    }

    private fun paint(scale: Float, face: Typeface) =
        TextPaint(TextPaint.ANTI_ALIAS_FLAG or TextPaint.SUBPIXEL_TEXT_FLAG).apply {
            textSize = em * scale
            typeface = face
            textLocale = format.locale
        }

    private fun TextPaint.lineHeight() = fontMetrics.descent - fontMetrics.ascent

    private companion object {
        val HEADING_SCALE = floatArrayOf(1.65f, 1.4f, 1.15f, 1.05f, 1f, 1f)
    }
}

/** Uses the font's own small capitals, or plain letters if it has none. */
private class SmallCapsSpan : android.text.style.MetricAffectingSpan() {
    override fun updateMeasureState(paint: TextPaint) {
        paint.fontFeatureSettings = "smcp"
    }

    override fun updateDrawState(paint: TextPaint) = updateMeasureState(paint)
}
