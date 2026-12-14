package io.github.daryl_st.recto.ui

import io.github.daryl_st.recto.core.Annotation
import io.github.daryl_st.recto.core.BookInfo
import io.github.daryl_st.recto.core.Position
import io.github.daryl_st.recto.core.TocEntry
import io.github.daryl_st.recto.layout.Link
import io.github.daryl_st.recto.layout.Stretch

/** What every open book can do, whether its text flows or its pages are fixed. */
interface OpenBook {
    val info: BookInfo

    /** False for comics, which have nothing to search or highlight. */
    val hasText: Boolean
    val position: Position

    /** Where reading stopped for a jump elsewhere, to return to. */
    val origin: Position?

    /** A link was just followed, so going back must be easy. */
    val isAway: Boolean

    /** Nothing in the book can be shown. */
    val failed: Boolean

    /** What is on screen, or null while nothing is. */
    val here: Stretch?

    fun open(entry: TocEntry)
    fun follow(link: Link)

    /** Shows a place without losing the one being read. */
    fun goTo(place: Place)

    /** Goes back to where reading stopped. */
    fun goBack()
    fun seek(fraction: Float)

    /** From 0 to 1. */
    fun progress(): Float

    /** How far a place is, such as "12%" or "Page 12". */
    fun label(position: Position): String
    fun label(progress: Float): String

    /** Title of the section on screen. */
    fun title(): String

    /** Title for a chapter as a whole, also when it is not loaded. */
    fun chapterTitle(chapter: Int): String

    /** The normalized text between two offsets of a chapter near the current page. */
    fun text(chapter: Int, from: Int, to: Int): String

    /** An unsaved annotation; a bookmark if there is nothing between the offsets. */
    fun annotate(book: Long, chapter: Int, from: Int, to: Int): Annotation
    fun close()
}
