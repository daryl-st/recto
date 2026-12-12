package io.github.daryl_st.recto.layout

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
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

/** A page, or a tile when scrolling. It covers chapter offsets [start, end). */
class Page(
    val chapter: Int,
    val start: Int,
    val end: Int,
    val items: List<PageItem>,
    /** Height of the content, including space that belongs after it. */
    val height: Int,
    val format: PageFormat,
    private val ink: Ink,
) {
    val images get() = items.filterIsInstance<ImageItem>()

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
    fun draw(canvas: Canvas, text: Int, muted: Int, accent: Int, bitmaps: Map<String, Bitmap>) {
        ink.text = text
        ink.muted = muted
        ink.accent = accent
        for (item in items) {
            when (item) {
                is TextItem -> drawText(canvas, item)
                is ImageItem -> bitmaps[item.path]?.let {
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
    }
}
