package io.github.daryl_st.recto.layout

import android.graphics.RectF
import io.github.daryl_st.recto.core.PageLink
import java.util.Locale
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/** A page with a fixed layout. Its chapter is the page number, and coordinates are in page units. */
class Leaf(
    override val chapter: Int,
    val width: Float,
    private val tall: Float,
    val text: String = "",
    /** Left, top, right and bottom of every character of [text]. */
    private val boxes: FloatArray = FloatArray(0),
    private val links: List<PageLink> = emptyList(),
    private val locale: Locale = Locale.getDefault(),
) : Sheet {
    override val start get() = 0

    /** Pages without text still have a place for a bookmark. */
    override val end = min(text.length, boxes.size / 4).coerceAtLeast(1)
    override val height get() = tall.toInt()
    private val letters = min(text.length, boxes.size / 4)

    private fun left(i: Int) = boxes[i * 4]
    private fun top(i: Int) = boxes[i * 4 + 1]
    private fun right(i: Int) = boxes[i * 4 + 2]
    private fun bottom(i: Int) = boxes[i * 4 + 3]

    override fun areas(from: Int, to: Int): List<RectF> {
        val out = ArrayList<RectF>()
        for (i in from.coerceAtLeast(0) until to.coerceAtMost(letters)) {
            if (right(i) <= left(i)) continue
            val last = out.lastOrNull()
            // Letters of one line overlap in height, and have no large gap between them.
            val shared = if (last == null) 0f else min(last.bottom, bottom(i)) - max(last.top, top(i))
            val tall = bottom(i) - top(i)
            val isSameLine = last != null && shared > 0.5f * min(tall, last.height()) &&
                left(i) <= last.right + 2 * tall && right(i) >= last.left - 2 * tall
            if (isSameLine) last.union(left(i), top(i), right(i), bottom(i)) else out += RectF(left(i), top(i), right(i), bottom(i))
        }
        return out
    }

    /** The letter nearest to a point, where being on another line counts more. */
    private fun letterNear(x: Float, y: Float): Int? {
        var best = -1
        var least = Float.MAX_VALUE
        for (i in 0 until letters) {
            if (right(i) <= left(i)) continue
            val aside = max(0f, max(left(i) - x, x - right(i)))
            val away = max(0f, max(top(i) - y, y - bottom(i)))
            val distance = aside + 4 * away
            if (distance < least) {
                least = distance
                best = i
            }
        }
        return best.takeIf { it >= 0 }
    }

    override fun offsetNear(x: Float, y: Float): Int? {
        val i = letterNear(x, y) ?: return null
        val isAfter = (x > (left(i) + right(i)) / 2) != isRightToLeftAt(i)
        return if (isAfter) i + Character.charCount(text.codePointAt(i)) else i
    }

    override fun wordAt(x: Float, y: Float, slack: Float): IntRange? {
        val i = letterNear(x, y) ?: return null
        if (x < left(i) - slack || x > right(i) + slack || y < top(i) - slack || y > bottom(i) + slack) return null
        return wordAt(i)
    }

    override fun wordAt(offset: Int): IntRange? = if (text.isEmpty()) null else wordIn(text, offset.coerceIn(0, text.length), locale)

    override fun isRightToLeftAt(offset: Int): Boolean = when (text.getOrNull(offset)?.let(Character::getDirectionality)) {
        Character.DIRECTIONALITY_RIGHT_TO_LEFT, Character.DIRECTIONALITY_RIGHT_TO_LEFT_ARABIC -> true
        else -> false
    }

    override fun linkAt(x: Float, y: Float): Link? {
        fun distance(link: PageLink) =
            max(0f, max(link.left - x, x - link.right)) + max(0f, max(link.top - y, y - link.bottom))
        return links.minByOrNull(::distance)?.takeIf { distance(it) <= abs(width) / 100 }?.let { Link(it.target) }
    }
}
