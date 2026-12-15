package com.ryuk.recto.speech

import android.icu.text.BreakIterator
import java.util.Locale

/** A stretch of running text, such as a paragraph, and where it starts in its chapter. */
class Passage(val start: Int, val text: String)

/** Something to say in one go. Apart from words that were divided between lines, places in [text] match the original. */
data class Sentence(val chapter: Int, val start: Int, val end: Int, val text: String)

fun sentences(chapter: Int, passages: List<Passage>, locale: Locale): List<Sentence> {
    val breaks = BreakIterator.getSentenceInstance(locale)
    val out = ArrayList<Sentence>()
    for (passage in passages) {
        // Line breaks and pictures would make a voice stumble.
        val text = passage.text.clean()
        breaks.setText(text)
        var from = 0
        while (from < text.length) {
            var to = breaks.following(from).takeIf { it != BreakIterator.DONE } ?: text.length
            if (to < text.length && ABBREVIATION.containsMatchIn(text.substring(from, to))) {
                // Not the end yet: find the next one.
                while (to < text.length && ABBREVIATION.containsMatchIn(text.substring(from, to))) {
                    to = breaks.following(to).takeIf { it != BreakIterator.DONE } ?: text.length
                }
            }
            // Voices refuse very long texts.
            if (to - from > LONGEST) to = text.lastIndexOf(' ', from + LONGEST).let { if (it > from) it + 1 else from + LONGEST }
            val said = text.substring(from, to)
            if (said.any(Char::isLetterOrDigit)) {
                val lead = said.length - said.trimStart().length
                val body = said.trim()
                val start = passage.start + from + lead
                val original = passage.text.substring(from + lead, from + lead + body.length)
                out += Sentence(chapter, start, start + body.length, if (DIVIDED.containsMatchIn(original)) DIVIDED.replace(original, "").clean() else body)
            }
            from = to
        }
    }
    return out
}

private fun String.clean() = replace('\n', ' ').replace('\r', ' ').replace('\uFFFC', ' ')

/** A hyphen at the end of a line, as in PDFs. */
private val DIVIDED = Regex("""(?<=\p{Ll})-\r?\n(?=\p{Ll})""")

/**
 * Titles and initials before a name. "I." is left out, as it ends many
 * sentences, and so is a letter after a sign, as in "x + C."
 */
private val ABBREVIATION = Regex(
    """(?:^|[\s("“‘'])(?<![-+=−×÷<>±]\s)(?:Mr|Mrs|Ms|Dr|St|Prof|Rev|Gen|Col|Capt|Lt|Sgt|Hon|Messrs|Mme|Mlle|Sr|Sra|Hr|Fr|vs|cf|[A-HJ-Z])\.\s+$""",
)
private const val LONGEST = 1_500

/**
 * The part of a printed page worth reading aloud: without a running head
 * such as "HOW TO INTEGRATE 191" or a page number at its top or bottom.
 * [nearby] holds the texts of pages close by, keyed by how far away they
 * are, such as -2 or 1. A line is a running head if a page nearby has one
 * in the same place numbered as far apart as the pages are, or the same
 * line apart from its numbers.
 */
fun bodyOf(page: String, nearby: Map<Int, String>): IntRange {
    val lines = lines(page)
    if (lines.size < 2) return page.indices
    fun isRunning(line: String, other: (String) -> String?): Boolean {
        if (line.length > RUNNING_LINE || line.trimEnd().lastOrNull() in ENDINGS) return false
        val key = line.key()
        // A page number on its own, perhaps with dashes or in Roman numerals.
        if (key.isEmpty() || ROMAN.matches(key)) return line.length <= 12 && line.any(Char::isLetterOrDigit)
        val number = line.pageNumber()
        return nearby.any { (away, text) ->
            val there = other(text) ?: return@any false
            (number != null && there.pageNumber() == number + away) || (key.length >= 3 && there.key() == key)
        }
    }
    var first = 0
    var last = lines.lastIndex
    if (isRunning(page.substring(lines[first])) { lines(it).firstOrNull()?.let(it::substring) }) first++
    if (last > first && isRunning(page.substring(lines[last])) { lines(it).lastOrNull()?.let(it::substring) }) last--
    return lines[first].first..lines[last].last
}

/** Where each line with something in it is. */
private fun lines(text: String): List<IntRange> {
    val out = ArrayList<IntRange>()
    var start = 0
    while (start <= text.length) {
        val end = text.indexOf('\n', start).let { if (it < 0) text.length else it }
        if (text.substring(start, end).isNotBlank()) out += start until end
        start = end + 1
    }
    return out
}

/** A line without its numbers, spacing or case. */
private fun String.key() = lowercase().filterNot { it.isDigit() }.replace(Regex("""[\s\-–—.·|]+"""), " ").trim()

/** The number at the start or end of a line, as in "12 TITLE" or "TITLE 12". */
private fun String.pageNumber() = (EDGE_NUMBER.find(trim())?.groupValues?.drop(1)?.firstOrNull { it.isNotEmpty() })?.toIntOrNull()

private const val RUNNING_LINE = 80
private val ENDINGS = setOf('.', '!', '?', ':', ';', ',')
private val ROMAN = Regex("[ivxlc]+")
private val EDGE_NUMBER = Regex("""^(\d{1,5})\s|\s(\d{1,5})$""")
