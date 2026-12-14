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

/** Titles and initials before a name. "I." is left out, as it ends many sentences. */
private val ABBREVIATION = Regex(
    """(?:^|[\s("“‘'])(?:Mr|Mrs|Ms|Dr|St|Prof|Rev|Gen|Col|Capt|Lt|Sgt|Hon|Messrs|Mme|Mlle|Sr|Sra|Hr|Fr|vs|cf|[A-HJ-Z])\.\s+$""",
)
private const val LONGEST = 1_500
