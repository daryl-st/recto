package com.ryuk.recto.ui

import com.ryuk.recto.core.Annotation
import com.ryuk.recto.core.BookInfo
import com.ryuk.recto.core.Position
import com.ryuk.recto.core.TocEntry
import com.ryuk.recto.layout.Link
import com.ryuk.recto.layout.Stretch
import com.ryuk.recto.speech.Passage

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

    /** Pages are turned, not scrolled. */
    val isPaged: Boolean

    /** Changes whenever the reader moves to another place in one go. */
    val jumps: Int

    /** Where someone who starts reading now would begin. */
    val readingFrom: Place

    /** Whether any of this text is on the page being read. */
    fun shows(chapter: Int, from: Int, to: Int): Boolean

    /** The running text of a chapter, for reading it aloud. Empty if there is none. */
    suspend fun prose(chapter: Int): List<Passage>

    /** Moves on to a place that is being read aloud. [slide] turns one page visibly, if it can. */
    fun readOn(place: Place, slide: () -> Boolean)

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
    /** Gives back memory that can be made again, all of it if [hard], when Android runs short. */
    fun trim(hard: Boolean) {}

    fun close()
}
