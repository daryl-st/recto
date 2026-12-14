package io.github.daryl_st.recto.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withLink
import androidx.compose.ui.unit.dp
import io.github.daryl_st.recto.core.Definition
import io.github.daryl_st.recto.data.Lookup
import kotlinx.coroutines.launch

/** The first meaning of a word, above the selection menu. Touching it shows the rest. */
@Composable
fun FirstMeaning(found: List<Definition>, onMore: () -> Unit) {
    val first = found.firstOrNull() ?: return
    Column(
        Modifier
            .width(296.dp)
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClickLabel = "Show all meanings", role = Role.Button, onClick = onMore)
            .padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
        Headword(first)
        Words(first.senses.firstOrNull()?.meaning.orEmpty(), Type.label.copy(fontWeight = FontWeight.Normal), Modifier.padding(top = 2.dp), maxLines = 3)
    }
    Box(Modifier.width(272.dp).height(1.dp).background(palette.line))
}

@Composable
private fun Headword(definition: Definition, modifier: Modifier = Modifier) {
    Row(modifier) {
        Words(definition.word, Type.title, Modifier.weight(1f, fill = false).alignByBaseline(), maxLines = 1)
        Words(definition.part, Type.small, Modifier.padding(start = 10.dp).alignByBaseline(), palette.muted)
    }
}

/** Every meaning. Words with the same meaning lead to their own. */
@Composable
fun DefinitionSheet(found: List<Definition>, lookup: Lookup, onClose: () -> Unit) {
    val path = remember(found) { mutableStateListOf(found) }
    val scope = rememberCoroutineScope()
    BottomSheet(onClose, spacing = Arrangement.spacedBy(12.dp)) {
        if (path.size > 1) {
            IconButton("Back to ${path[path.size - 2].first().word}", Modifier.offset(x = (-14).dp), onClick = { path.removeAt(path.lastIndex) }, draw = BackIcon)
        }
        for (definition in path.last()) key(path.size, definition.word, definition.part) {
            Meanings(definition) { word ->
                scope.launch {
                    val next = lookup.find(word)
                    if (next.isNotEmpty()) path += next
                }
            }
        }
        Source(lookup)
    }
}

@Composable
private fun Meanings(definition: Definition, onWord: (String) -> Unit) {
    var showsAll by remember { mutableStateOf(false) }
    val count = definition.senses.size
    // One more line is better than a button that hides only one.
    val shown = if (showsAll || count <= FEW + 1) count else FEW
    Column(Modifier.fillMaxWidth().padding(bottom = 8.dp)) {
        Headword(definition, Modifier.semantics { heading() })
        definition.senses.take(shown).forEachIndexed { index, sense ->
            Row(Modifier.padding(top = 10.dp)) {
                if (count > 1) Words("${index + 1}", Type.small, Modifier.width(24.dp).padding(top = 5.dp), palette.muted)
                Column(Modifier.weight(1f)) {
                    Words(sense.meaning, Type.body)
                    for (example in sense.examples.take(2)) {
                        Words("“$example”", Type.label.copy(fontStyle = FontStyle.Italic, fontWeight = FontWeight.Normal), Modifier.padding(top = 3.dp), palette.muted)
                    }
                    if (sense.synonyms.isNotEmpty()) Words(links(sense.synonyms.take(6), onWord), Type.label, Modifier.padding(top = 4.dp))
                }
            }
        }
        if (shown < count) TextButton("All $count meanings", Modifier.offset(x = (-24).dp)) { showsAll = true }
    }
}

@Composable
private fun links(words: List<String>, onWord: (String) -> Unit): AnnotatedString {
    val style = TextLinkStyles(SpanStyle(color = palette.accent))
    return buildAnnotatedString {
        words.forEachIndexed { index, word ->
            if (index > 0) append(", ")
            withLink(LinkAnnotation.Clickable(word, style) { onWord(word) }) { append(word) }
        }
    }
}

@Composable
private fun Source(lookup: Lookup) {
    val scope = rememberCoroutineScope()
    var license by remember { mutableStateOf<String?>(null) }
    Box(
        Modifier.fillMaxWidth().clickable(role = Role.Button) {
            scope.launch { license = if (license == null) lookup.license() else null }
        }.padding(vertical = 16.dp),
        Alignment.CenterStart,
    ) { Words(license ?: "Open English WordNet, CC BY 4.0", Type.small, color = palette.muted) }
}

/** Meanings shown at first. */
private const val FEW = 5
