package com.ryuk.recto.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.combinedClickable
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.ryuk.recto.core.Annotation

private enum class Tab(val label: String) { Contents("Contents"), Highlights("Highlights"), Bookmarks("Bookmarks") }

/** The table of contents and everything marked in the book. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ContentsSheet(reader: OpenBook, marks: Marks?, onExport: () -> Unit, onClose: () -> Unit, onChosen: () -> Unit) {
    val toc = reader.info.toc
    var tab by rememberSaveable { mutableStateOf(if (toc.isNotEmpty()) Tab.Contents else if (reader.hasText) Tab.Highlights else Tab.Bookmarks) }
    val here = reader.title()
    val active = toc.indexOfFirst { it.title == here }
    ModalBottomSheet(onDismissRequest = onClose, containerColor = palette.surface, contentColor = palette.ink) {
        Row(Modifier.padding(horizontal = 24.dp), Arrangement.spacedBy(8.dp)) {
            for (choice in Tab.entries) {
                val isUseful = when (choice) {
                    Tab.Contents -> toc.isNotEmpty()
                    Tab.Highlights -> reader.hasText
                    Tab.Bookmarks -> true
                }
                if (isUseful) Chip(choice.label, tab == choice) { tab = choice }
            }
        }
        val open: (Annotation) -> Unit = { reader.goTo(it.place); onChosen() }
        when (tab) {
            Tab.Contents -> LazyColumn(
                Modifier.fillMaxWidth(),
                rememberLazyListState(initialFirstVisibleItemIndex = (active - 3).coerceAtLeast(0)),
                contentPadding = PaddingValues(top = 8.dp, bottom = 24.dp),
            ) {
                itemsIndexed(toc) { index, entry ->
                    Words(
                        entry.title,
                        if (entry.depth == 0u) Type.body.copy(fontFamily = Type.title.fontFamily) else Type.body,
                        Modifier
                            .fillMaxWidth()
                            .clickable { reader.open(entry); onChosen() }
                            .padding(start = 28.dp + 18.dp * entry.depth.toInt().coerceAtMost(4), end = 28.dp, top = 13.dp, bottom = 13.dp),
                        if (index == active) palette.accent else palette.ink,
                    )
                }
            }
            Tab.Highlights -> {
                val highlights = marks?.highlights.orEmpty()
                if (highlights.isEmpty()) Hint("Press and hold a word to highlight it or write a note.") else LazyColumn(
                    Modifier.fillMaxWidth(), contentPadding = PaddingValues(top = 8.dp, bottom = 24.dp),
                ) {
                    marked(highlights, open) { marks?.remove(it) }
                    item { TextButton("Save as Markdown", Modifier.padding(horizontal = 4.dp), onExport) }
                }
            }
            Tab.Bookmarks -> {
                val bookmarks = marks?.bookmarks.orEmpty()
                if (bookmarks.isEmpty()) Hint("Tap the middle of a page, then the ribbon, to bookmark it.") else LazyColumn(
                    Modifier.fillMaxWidth(), contentPadding = PaddingValues(top = 8.dp, bottom = 24.dp),
                ) { marked(bookmarks, open) { marks?.remove(it) } }
            }
        }
    }
}

@Composable
private fun Hint(text: String) = Words(
    text, Type.body, Modifier.fillMaxWidth().padding(horizontal = 40.dp, vertical = 56.dp), palette.muted, align = TextAlign.Center,
)

private fun LazyListScope.marked(list: List<Annotation>, onOpen: (Annotation) -> Unit, onRemove: (Annotation) -> Unit) {
    items(list, key = { it.id }) { Marked(it, { onOpen(it) }, { onRemove(it) }) }
}

@Composable
private fun Marked(annotation: Annotation, onOpen: () -> Unit, onRemove: () -> Unit) {
    val color = if (annotation.isBookmark) palette.accent else palette.markers[annotation.color.toInt().coerceIn(palette.markers.indices)]
    val haptics = LocalHapticFeedback.current
    // Pressing and holding asks once, in place, before anything is removed.
    var asking by remember(annotation.id) { mutableStateOf(false) }
    val kind = if (annotation.isBookmark) "bookmark" else if (annotation.note.isNotEmpty()) "note" else "highlight"
    Column(
        Modifier
            .fillMaxWidth()
            .combinedClickable(
                role = Role.Button, onLongClickLabel = "Remove",
                onClick = { if (asking) asking = false else onOpen() },
                onLongClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                    asking = true
                },
            )
            .semantics { customActions = listOf(CustomAccessibilityAction("Remove $kind") { onRemove(); true }) }
            .padding(start = 28.dp, end = 28.dp, top = 12.dp, bottom = 12.dp),
    ) {
        Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
            Box(Modifier.width(3.dp).fillMaxHeight().background(color, RoundedCornerShape(2.dp)))
            Column(Modifier.padding(start = 14.dp)) {
                val quote = annotation.quote.replace('\n', ' ').replace("\uFFFC", "").trim()
                // Pages without text are known by their number.
                if (quote.isNotEmpty()) Words(
                    if (annotation.isBookmark) "$quote…" else quote, Type.body.copy(fontFamily = Type.title.fontFamily),
                    maxLines = if (annotation.isBookmark) 2 else 4,
                )
                if (annotation.note.isNotEmpty()) Words(annotation.note, Type.body, Modifier.padding(top = 6.dp), maxLines = 8)
                val place = listOf(annotation.section, percent(annotation.progress)).filter { it.isNotEmpty() }
                Words(place.joinToString("  ·  "), Type.small, Modifier.padding(top = 6.dp), palette.muted, maxLines = 1)
            }
        }
        AnimatedVisibility(asking) {
            Row(Modifier.fillMaxWidth().padding(top = 6.dp), Arrangement.End, Alignment.CenterVertically) {
                Words("Remove this $kind?", Type.small, Modifier.weight(1f).padding(start = 17.dp), palette.muted)
                TextButton("Keep") { asking = false }
                TextButton("Remove", onClick = onRemove)
            }
        }
    }
}

/** Opens the system's dialog for saving a file. */
@Composable
fun rememberExport(model: AppModel, book: Long, title: String): () -> Unit {
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/markdown")) { uri ->
        uri?.let { model.export(it, book) }
    }
    val name = title.replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), " ").trim().take(80).ifEmpty { "Book" }
    return { launcher.launch("$name.md") }
}

/** Highlights, notes and bookmarks of every book. */
@Composable
fun Notebook(model: AppModel, onClose: () -> Unit) {
    BackHandler(onBack = onClose)
    LaunchedEffect(Unit) { model.readNotebook() }
    val books = model.notebook
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    val export = rememberExport(model, 0, "Recto notes")
    Column(Modifier.fillMaxSize().background(palette.paper).padding(top = insets.calculateTopPadding())) {
        HomeTabs(model) { if (!books.isNullOrEmpty()) TextButton("Save all", onClick = export) }
        if (books == null) return@Column
        if (books.isEmpty()) {
            Hint("Nothing here yet. While reading, press and hold a word to highlight it or write a note.")
            return@Column
        }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = insets.calculateBottomPadding() + 24.dp)) {
            for (book in books) {
                item("book ${book.id}") {
                    Column(Modifier.padding(start = 28.dp, end = 28.dp, top = 20.dp, bottom = 6.dp)) {
                        Words(shownTitle(book.title), Type.title, Modifier.semantics { heading() }, maxLines = 2)
                        if (book.author.isNotEmpty()) Words(book.author, Type.small, Modifier.padding(top = 2.dp), palette.muted, maxLines = 1)
                    }
                }
                marked(book.annotations, model::open) { model.remove(it) }
            }
        }
    }
}

/** Writing a note. It is kept however the sheet is closed. */
@Composable
fun NoteSheet(quote: String, note: String, onDone: (String) -> Unit) {
    var text by rememberSaveable { mutableStateOf(note) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(focus) { focus.requestFocus() }
    BottomSheet({ onDone(text) }, spacing = Arrangement.spacedBy(12.dp)) {
        Words(quote.replace('\n', ' '), Type.body.copy(fontFamily = Type.title.fontFamily), color = palette.muted, maxLines = 3)
        val shape = RoundedCornerShape(12.dp)
        BasicTextField(
            text, { text = it },
            Modifier.fillMaxWidth().focusRequester(focus).semantics { contentDescription = "Note" },
            textStyle = Type.body.copy(color = palette.ink),
            cursorBrush = SolidColor(palette.accent),
            keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences),
            maxLines = 10,
        ) { field ->
            Box(
                Modifier.fillMaxWidth().heightIn(min = 112.dp).clip(shape).background(palette.paper).border(1.dp, palette.line, shape).padding(16.dp),
            ) {
                if (text.isEmpty()) Words("Write a note", Type.body, color = palette.muted)
                field()
            }
        }
        TextButton("Done", Modifier.align(Alignment.End)) { onDone(text) }
    }
}
