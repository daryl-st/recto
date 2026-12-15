package com.ryuk.recto.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.ryuk.recto.speech.Passage
import com.ryuk.recto.speech.sentences
import java.util.Locale

/**
 * The sentences on a page and the highlights already there, for someone who
 * uses a screen reader and cannot select by touch. Choosing one selects it,
 * and the usual menu follows: highlight, note, copy, look up or share.
 */
@Composable
fun ChooseTextSheet(chapter: Int, passages: List<Passage>, marks: Marks?, onClose: () -> Unit, onChosen: (Selection) -> Unit) {
    val from = passages.minOfOrNull { it.start } ?: 0
    val to = passages.maxOfOrNull { it.start + it.text.length } ?: 0
    val said = remember(chapter, passages) { sentences(chapter, passages, Locale.getDefault()) }
    val marked = marks?.highlights.orEmpty().filter { it.chapter.toInt() == chapter && it.start.toInt() < to && it.end.toInt() > from }
    BottomSheet(onClose, spacing = Arrangement.spacedBy(0.dp)) {
        Words("Select text", Type.title, Modifier.padding(bottom = 8.dp).semantics { heading() })
        if (marked.isNotEmpty()) {
            Words("Highlights", Type.small, Modifier.padding(top = 8.dp).semantics { heading() }, palette.muted)
            for (mark in marked) {
                ActionRow(mark.quote.replace('\n', ' '), mark.note.ifEmpty { null }) {
                    onChosen(Selection(chapter, mark.start.toInt(), mark.end.toInt(), mark.id))
                }
            }
            Words("Sentences", Type.small, Modifier.padding(top = 16.dp).semantics { heading() }, palette.muted)
        }
        for (sentence in said) ActionRow(sentence.text) { onChosen(Selection(chapter, sentence.start, sentence.end)) }
        if (said.isEmpty()) Words("There is no text on this page.", Type.body, color = palette.muted)
    }
}
