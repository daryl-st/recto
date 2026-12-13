package io.github.daryl_st.recto.layout

import android.graphics.RectF
import android.text.Layout
import android.text.Spanned
import android.text.style.LeadingMarginSpan
import java.text.BreakIterator
import java.util.Locale
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/**
 * Where characters are. Android's own answers leave out the space that
 * justification adds, so stretched lines are measured here.
 */
private class Line(private val item: TextItem, private val index: Int) {
    private val layout = item.layout
    private val text = layout.text
    val start = layout.getLineStart(index)
    val isRightToLeft = layout.getParagraphDirection(index) == Layout.DIR_RIGHT_TO_LEFT

    /** Without the spaces at the end, which are not shown. */
    val end = run {
        var last = layout.getLineEnd(index)
        while (last > start && text[last - 1].isWhitespace()) last--
        last
    }
    private val margin by lazy(LazyThreadSafetyMode.NONE) {
        (text as? Spanned)?.getSpans(0, text.length, LeadingMarginSpan::class.java)
            ?.sumOf { it.getLeadingMargin(true) }?.toFloat() ?: 0f
    }

    private val edge = if (isRightToLeft) layout.getParagraphRight(index).toFloat() else layout.getParagraphLeft(index).toFloat()

    /** Fills the width from edge to edge. */
    private val isStretched = layout.getLineEnd(index).let { full ->
        item.isJustified && full < text.length && text[full - 1] != '\n' && (start until end).any { text[it] == ' ' }
    }

    /** What each space gains. Measuring takes time, so only when it is needed. */
    private val stretch by lazy(LazyThreadSafetyMode.NONE) {
        val full = layout.getLineEnd(index)
        val spaces = spacesBefore(end)
        val hyphen = if (end == full && text[end - 1].isLetter() && text[end].isLetter()) layout.paint.measureText("-") else 0f
        (layout.getParagraphRight(index) - layout.getParagraphLeft(index) - natural(end) - hyphen) / spaces
    }

    private fun spacesBefore(offset: Int) = (start until offset).count { text[it] == ' ' }

    private fun natural(offset: Int) =
        if (offset <= start) 0f else Layout.getDesiredWidth(text, start, offset, layout.paint) - margin

    fun x(offset: Int): Float {
        val at = offset.coerceIn(start, end)
        if (isStretched) {
            if (at == start) return edge
            if (at == end) return if (isRightToLeft) layout.getParagraphLeft(index).toFloat() else layout.getParagraphRight(index).toFloat()
            val along = natural(at) + spacesBefore(at) * stretch
            return if (isRightToLeft) edge - along else edge + along
        }
        // The end of a line is also the start of the next one.
        if (at == end) return if (isRightToLeft) layout.getLineLeft(index) else layout.getLineRight(index)
        return layout.getPrimaryHorizontal(at)
    }

    fun offsetNear(x: Float): Int {
        if (!isStretched) return layout.getOffsetForHorizontal(index, x).coerceIn(start, end)
        var low = start
        var high = end
        while (high - low > 1) {
            val middle = (low + high) / 2
            if ((x(middle) <= x) != isRightToLeft) low = middle else high = middle
        }
        var nearest = if (abs(x(low) - x) <= abs(x(high) - x)) low else high
        while (nearest > start && nearest < end && !startsCharacter(text[nearest])) nearest--
        return nearest
    }

    private fun startsCharacter(c: Char) = !c.isLowSurrogate() && when (Character.getType(c).toByte()) {
        Character.NON_SPACING_MARK, Character.ENCLOSING_MARK, Character.COMBINING_SPACING_MARK -> false
        else -> c != '‍'
    }
}

/** [x] and [y] are on the page; the result is in the block. */
internal fun TextItem.offsetNear(x: Float, y: Float): Int {
    val inside = (y - this.y).toInt().coerceIn(0, max(height - 1, 0))
    val line = layout.getLineForVertical(inside + layout.getLineTop(firstLine)).coerceIn(firstLine, endLine - 1)
    return Line(this, line).offsetNear(x - this.x)
}

/** Adds the areas of block offsets [from, to), as tall as the letters. */
internal fun TextItem.addAreas(from: Int, to: Int, out: MutableList<RectF>) {
    val length = layout.text.length
    if (from >= to || from >= length || to <= 0) return
    val shift = y - layout.getLineTop(firstLine)
    val metrics = layout.paint.fontMetrics
    val first = max(layout.getLineForOffset(from.coerceIn(0, length)), firstLine)
    for (index in first until endLine) {
        if (layout.getLineStart(index) >= to) break
        val line = Line(this, index)
        val a = max(from, line.start)
        val b = min(to, line.end)
        if (a >= b) continue
        val one = line.x(a)
        val other = line.x(b)
        val baseline = (layout.getLineBaseline(index) + shift).toFloat()
        out += RectF(x + min(one, other), baseline + metrics.ascent, x + max(one, other), baseline + metrics.descent)
    }
}

/** The word at [offset], or the one before it. Paragraphs can be huge, so only the surroundings are looked at. */
internal fun wordIn(text: CharSequence, offset: Int, locale: Locale): IntRange? {
    val from = max(0, offset - WINDOW)
    val part = text.subSequence(from, min(text.length, offset + WINDOW)).toString()
    if (part.none { it.isLetterOrDigit() }) return null
    val words = BreakIterator.getWordInstance(locale)
    words.setText(part)
    var at = (offset - from).coerceIn(0, part.length - 1)
    while (at > 0 && !part[at].isLetterOrDigit() && !part[at].isSurrogate()) at--
    if (!part[at].isLetterOrDigit()) at = part.indices.first { part[it].isLetterOrDigit() }
    val end = words.following(at).let { if (it == BreakIterator.DONE) part.length else it }
    val start = words.previous().let { if (it == BreakIterator.DONE) 0 else it }
    return if (start < end) from + start..from + end else null
}

private const val WINDOW = 120
