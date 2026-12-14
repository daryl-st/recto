package io.github.daryl_st.recto.layout

import android.graphics.RectF

/** Where a link leads, and its text, if known. */
data class Link(val target: String, val label: String = "")

/** A stretch of a book: chapter offsets [start, end). */
interface Stretch {
    val chapter: Int
    val start: Int
    val end: Int
}

/**
 * A piece of the book as it is shown, with text that can be touched. Points
 * and areas are in the sheet's own coordinates.
 */
interface Sheet : Stretch {
    val height: Int

    /** The word at a point, as chapter offsets, or null if there is no text. */
    fun wordAt(x: Float, y: Float, slack: Float): IntRange?

    /** The word at or before a chapter offset. */
    fun wordAt(offset: Int): IntRange?

    /** Chapter offset nearest to a point. */
    fun offsetNear(x: Float, y: Float): Int?

    /** Areas covered by the text of chapter offsets [from, to), one per line. */
    fun areas(from: Int, to: Int): List<RectF>

    fun isRightToLeftAt(offset: Int): Boolean

    fun linkAt(x: Float, y: Float): Link?
}
