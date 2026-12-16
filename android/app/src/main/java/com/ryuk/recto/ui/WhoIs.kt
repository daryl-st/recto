package com.ryuk.recto.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.ryuk.recto.core.Definition
import com.ryuk.recto.core.Hit
import com.ryuk.recto.core.Mentions

/** A name that was selected, and where it was met before that place. */
class Named(val name: String, val mentions: Mentions, val selection: Selection)

/** The latest mentions shown, apart from the first. */
const val RECENT_MENTIONS = 6

/**
 * Whether selected text looks like the name of someone or somewhere: a few
 * words with capitals, such as "Pip" or "Miss Havisham" or "Isle of Man".
 */
fun looksLikeName(text: String): Boolean {
    if (text.length !in 2..40 || '\n' in text) return false
    val words = text.split(' ').filter(String::isNotEmpty)
    if (words.size !in 1..4) return false
    fun capital(word: String) = word.first().isUpperCase()
    return capital(words.first()) && capital(words.last()) && words.all { capital(it) || it.length <= 3 }
}

/**
 * Whether it is used as a name in the book so far. Words that also appear
 * without a capital are ordinary words, often at the start of a sentence;
 * so is a word seen for the first time that the dictionary knows in small letters.
 */
fun isName(mentions: Mentions, meanings: List<Definition>): Boolean {
    if (mentions.uncased.toLong() * 4 > mentions.count.toLong()) return false
    return mentions.count >= 2u || meanings.none { it.word.firstOrNull()?.isLowerCase() == true }
}

/** Above the selection menu: where a name was first met. Touching it shows more. */
@Composable
fun FirstMention(named: Named, reader: OpenBook?, onMore: () -> Unit) {
    val mentions = named.mentions
    val first = mentions.first
    Column(
        Modifier
            .width(296.dp)
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClickLabel = "Show where it was met", role = Role.Button, onClick = onMore)
            .padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
        Words(named.name, Type.title, maxLines = 1)
        val where = first?.let { reader?.chapterTitle(it.chapter.toInt()) }.orEmpty().let(::quiet)
        val text = when {
            first == null -> "The first time it appears"
            where.isNotEmpty() -> "First met in $where · ${times(mentions.count)} so far"
            else -> "Met ${times(mentions.count)} so far"
        }
        Words(text, Type.label.copy(fontWeight = FontWeight.Normal), Modifier.padding(top = 2.dp), palette.muted, maxLines = 2)
    }
    Box(Modifier.width(272.dp).height(1.dp).background(palette.line))
}

private fun times(count: UInt) = if (count == 1u) "once" else "$count times"

/**
 * Where a name was first met and its latest mentions, all before the place
 * where it was selected, so that nothing later is given away.
 */
@Composable
fun MentionsSheet(named: Named, reader: OpenBook, onGo: (Place) -> Unit, onClose: () -> Unit) {
    val mentions = named.mentions
    BottomSheet(onClose, spacing = Arrangement.spacedBy(4.dp)) {
        Words(named.name, Type.display, Modifier.semantics { heading() })
        Words(
            when (mentions.count) {
                0u -> "This is the first time it appears."
                else -> "Met ${times(mentions.count)} before here."
            },
            Type.body, Modifier.padding(top = 4.dp, bottom = 8.dp), palette.muted,
        )
        val first = mentions.first
        if (first != null) {
            Heading("First met")
            Mention(first, reader, null, onGo)
        }
        if (mentions.recent.isNotEmpty()) {
            Heading("Lately")
            val latest = mentions.recent.asReversed()
            latest.forEachIndexed { i, hit -> Mention(hit, reader, latest.getOrNull(i - 1), onGo) }
        }
        Words(
            "Only the pages up to here are looked through, so nothing ahead is given away.",
            Type.small, Modifier.padding(top = 16.dp), palette.muted,
        )
    }
}

@Composable
private fun Heading(text: String) =
    Words(text, Type.small, Modifier.padding(top = 16.dp, bottom = 4.dp).semantics { heading() }, palette.muted)

@Composable
private fun Mention(hit: Hit, reader: OpenBook, above: Hit?, onGo: (Place) -> Unit) {
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .clickable(role = Role.Button, onClickLabel = "Go there") { onGo(hit.place) }
            .padding(vertical = 10.dp),
    ) {
        // The chapter's name, unless the one above was in it too.
        val title = if (above?.chapter == hit.chapter) "" else quiet(reader.chapterTitle(hit.chapter.toInt()))
        if (title.isNotEmpty()) Words(title, Type.small, Modifier.padding(bottom = 4.dp), palette.muted, maxLines = 1)
        Snippet(hit, Modifier)
    }
}
