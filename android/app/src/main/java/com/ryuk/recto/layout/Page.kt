package com.ryuk.recto.layout

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.text.StaticLayout
import android.text.TextPaint
import android.text.style.CharacterStyle

/** Colors are applied when drawing, so changing the theme needs no new layout. */
class Ink {
    var text = 0
    var muted = 0
    var accent = 0
}

class LinkSpan(val target: String, private val ink: Ink) : CharacterStyle() {
    override fun updateDrawState(paint: TextPaint) {
        paint.color = ink.accent
    }
}

sealed interface PageItem {
    val y: Int
    fun at(y: Int): PageItem
}

/** Lines [firstLine, endLine) of a block. */
data class TextItem(
    val layout: StaticLayout,
    val firstLine: Int,
    val endLine: Int,
    val x: Int,
    override val y: Int,
    val blockStart: Int,
    val marker: String? = null,
    val isHeading: Boolean = false,
    /** Lines are stretched to the full width. */
    val isJustified: Boolean = false,
) : PageItem {
    override fun at(y: Int) = copy(y = y)
    val height get() = layout.getLineTop(endLine) - layout.getLineTop(firstLine)
    val text get() = layout.text.subSequence(layout.getLineStart(firstLine), layout.getLineEnd(endLine - 1))
}

data class ImageItem(
    val path: String,
    val alt: String,
    val x: Int,
    override val y: Int,
    val width: Int,
    val height: Int,
) : PageItem {
    override fun at(y: Int) = copy(y = y)
}

data class RuleItem(val x: Int, override val y: Int, val width: Int) : PageItem {
    override fun at(y: Int) = copy(y = y)
}

/** A colored stretch of text. [underline] is 0 for none. */
class Mark(val areas: List<RectF>, val color: Int, val underline: Int = 0)

/** A page, or a tile when scrolling. It covers chapter offsets [start, end). */
class Page(
    override val chapter: Int,
    override val start: Int,
    override val end: Int,
    val items: List<PageItem>,
    /** Height of the content, including space that belongs after it. */
    override val height: Int,
    val format: PageFormat,
    private val ink: Ink,
) : Sheet {
    val images = items.filterIsInstance<ImageItem>()

    /** Where the last thing on the page ends. */
    val bottom get() = when (val last = items.lastOrNull()) {
        is TextItem -> last.y + last.height
        is ImageItem -> last.y + last.height
        is RuleItem -> last.y + 2
        null -> 0
    }

    /** Chapter offset of the line at height [y]. */
    fun offsetAt(y: Int): Int {
        val item = items.filterIsInstance<TextItem>().lastOrNull { it.y <= y } ?: return start
        val line = item.layout.getLineForVertical(y - item.y + item.layout.getLineTop(item.firstLine))
        return item.blockStart + item.layout.getLineStart(line.coerceIn(item.firstLine, item.endLine - 1))
    }

    /** Height at which the line containing [offset] starts. */
    fun yOf(offset: Int): Int {
        val item = items.filterIsInstance<TextItem>().lastOrNull {
            it.blockStart + it.layout.getLineStart(it.firstLine) <= offset
        } ?: return 0
        val line = item.layout.getLineForOffset(offset - item.blockStart).coerceIn(item.firstLine, item.endLine - 1)
        return item.y + item.layout.getLineTop(line) - item.layout.getLineTop(item.firstLine)
    }

    override fun areas(from: Int, to: Int): List<RectF> {
        val out = ArrayList<RectF>()
        if (from >= end || to <= start) return out
        for (item in items) {
            if (item is TextItem) item.addAreas(from - item.blockStart, to - item.blockStart, out)
        }
        return out
    }

    override fun isRightToLeftAt(offset: Int): Boolean {
        val item = items.filterIsInstance<TextItem>().lastOrNull { it.blockStart <= offset } ?: return false
        return item.layout.isRtlCharAt((offset - item.blockStart).coerceIn(0, item.layout.text.length))
    }

    /** The text nearest to a point, or null on a page of pictures. */
    private fun textNear(y: Float): TextItem? = items.filterIsInstance<TextItem>().minByOrNull {
        when {
            y < it.y -> it.y - y
            y >= it.y + it.height -> y - it.y - it.height
            else -> 0f
        }
    }

    override fun offsetNear(x: Float, y: Float): Int? {
        val item = textNear(y) ?: return null
        return item.blockStart + item.offsetNear(x, y)
    }

    override fun wordAt(x: Float, y: Float, slack: Float): IntRange? {
        val item = items.firstOrNull { y >= it.y - slack && it is TextItem && y < it.y + it.height + slack } as? TextItem ?: return null
        if (x < item.x - slack || x > item.x + item.layout.width + slack) return null
        return wordNear(item, item.offsetNear(x, y))
    }

    override fun wordAt(offset: Int): IntRange? {
        val item = items.filterIsInstance<TextItem>().lastOrNull { it.blockStart <= offset } ?: return null
        return wordNear(item, (offset - item.blockStart).coerceIn(0, item.layout.text.length))
    }

    private fun wordNear(item: TextItem, offset: Int): IntRange? =
        wordIn(item.layout.text, offset, format.locale)?.let { it.first + item.blockStart..it.last + item.blockStart }

    override fun linkAt(x: Float, y: Float): Link? {
        val item = items.firstOrNull { it is TextItem && y >= it.y && y < it.y + it.height } as? TextItem ?: return null
        val text = item.layout.text as? android.text.Spanned ?: return null
        // Footnote marks are tiny, so accept touches a little to either side.
        for (nudge in intArrayOf(0, -12, 12, -24, 24)) {
            val at = item.offsetNear(x + nudge, y)
            val link = text.getSpans(at, at, LinkSpan::class.java).firstOrNull { span ->
                val area = ArrayList<RectF>()
                item.addAreas(text.getSpanStart(span), text.getSpanEnd(span), area)
                area.any { x >= it.left - 25 && x <= it.right + 25 && y >= it.top - 25 && y <= it.bottom + 25 }
            }
            if (link != null) return Link(link.target, text.substring(text.getSpanStart(link), text.getSpanEnd(link)))
        }
        return null
    }

    /** The picture at a point, unless it is only an ornament. */
    fun pictureAt(x: Float, y: Float): ImageItem? = images.firstOrNull {
        x >= it.x && x < it.x + it.width && y >= it.y && y < it.y + it.height && minOf(it.width, it.height) > 64 * format.density
    }

    /** The text on the page and where it is in the chapter, for choosing some of it without touching. */
    val passages by lazy(LazyThreadSafetyMode.NONE) {
        items.filterIsInstance<TextItem>().map { com.ryuk.recto.speech.Passage(it.blockStart + it.layout.getLineStart(it.firstLine), it.text.toString()) }
    }

    /** What a screen reader speaks. */
    val text by lazy(LazyThreadSafetyMode.NONE) {
        items.mapNotNull {
            when (it) {
                is TextItem -> it.text
                is ImageItem -> it.alt.ifBlank { null }
                is RuleItem -> null
            }
        }.joinToString("\n")
    }

    /** Main thread only: every page of a chapter shares its paints. */
    fun draw(canvas: Canvas, text: Int, muted: Int, accent: Int, bitmaps: Map<ImageItem, Bitmap>) {
        ink.text = text
        ink.muted = muted
        ink.accent = accent
        for (item in items) {
            when (item) {
                is TextItem -> drawText(canvas, item)
                is ImageItem -> bitmaps[item]?.let {
                    canvas.drawBitmap(
                        it, null, Rect(item.x, item.y, item.x + item.width, item.y + item.height), IMAGE_PAINT,
                    )
                }
                is RuleItem -> {
                    RULE_PAINT.color = ink.muted
                    canvas.drawRect(
                        item.x.toFloat(), item.y.toFloat(), (item.x + item.width).toFloat(), item.y + 2f, RULE_PAINT,
                    )
                }
            }
        }
    }

    /** Goes beneath the text, separately, as marks change while the text stays. */
    fun drawMarks(canvas: Canvas, marks: List<Mark>) {
        val corner = 3 * format.density
        for (mark in marks) {
            for (area in mark.areas) {
                MARK_PAINT.color = mark.color
                canvas.drawRoundRect(area, corner, corner, MARK_PAINT)
                if (mark.underline != 0) {
                    MARK_PAINT.color = mark.underline
                    canvas.drawRect(area.left, area.bottom - 1.5f * format.density, area.right, area.bottom, MARK_PAINT)
                }
            }
        }
    }

    private fun drawText(canvas: Canvas, item: TextItem) {
        val layout = item.layout
        val top = layout.getLineTop(item.firstLine)
        layout.paint.color = ink.text
        canvas.save()
        canvas.translate(item.x.toFloat(), (item.y - top).toFloat())
        if (item.marker != null) {
            val gap = layout.paint.textSize * 0.45f
            canvas.drawText(
                item.marker, -gap - layout.paint.measureText(item.marker), layout.getLineBaseline(0).toFloat(), layout.paint,
            )
        }
        if (item.firstLine > 0 || item.endLine < layout.lineCount) {
            // Italics overhang the sides, so clip only above and below.
            val overhang = layout.paint.textSize.toInt()
            canvas.clipRect(-overhang, top, layout.width + overhang, layout.getLineTop(item.endLine))
        }
        layout.draw(canvas)
        canvas.restore()
    }

    private companion object {
        val IMAGE_PAINT = Paint(Paint.FILTER_BITMAP_FLAG)
        val RULE_PAINT = Paint()
        val MARK_PAINT = Paint(Paint.ANTI_ALIAS_FLAG)
    }
}
