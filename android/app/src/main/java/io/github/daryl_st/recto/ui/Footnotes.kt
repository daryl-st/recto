package io.github.daryl_st.recto.ui

import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.daryl_st.recto.layout.Link
import io.github.daryl_st.recto.layout.Page

/** A footnote, set like the book itself. */
class Footnote(val link: Link, val tiles: List<Page>)

/** Shows a footnote without leaving the page. */
@Composable
fun FootnoteSheet(note: Footnote, reader: Reader, marks: Marks?, margins: PaddingValues) {
    val surface = remember(note) { Surface(marks, null, Selecting()) }
    // The same margins as the page, so the lines are as long as those above.
    BottomSheet(reader::closeNote, spacing = Arrangement.Top, side = margins.calculateStartPadding(LocalLayoutDirection.current)) {
        for (tile in note.tiles) {
            // Without the space that would follow it in the book.
            val height = with(LocalDensity.current) { (if (tile === note.tiles.last()) tile.bottom else tile.height).toDp() }
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(height)
                    .semantics { contentDescription = tile.text }
                    .pointerInput(tile) {
                        detectTapGestures { point ->
                            val link = tile.linkAt(point.x, point.y) ?: return@detectTapGestures
                            reader.closeNote()
                            // A number or an arrow leads back to the page beneath.
                            if (link.label.any(Char::isLetter)) reader.follow(link)
                        }
                    },
            ) { PageContent(tile, reader, surface, Modifier.fillMaxWidth().height(height)) }
        }
        TextButton("Go to note", Modifier.padding(top = 8.dp).offset(x = (-24).dp)) {
            reader.closeNote()
            reader.visit(note.link)
        }
    }
}
