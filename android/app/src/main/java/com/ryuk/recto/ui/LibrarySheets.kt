package com.ryuk.recto.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import com.ryuk.recto.core.BookStats
import com.ryuk.recto.core.ShelfBook
import com.ryuk.recto.data.Show
import com.ryuk.recto.data.Sort

/** Where books come from. Folders, backup and sync are kept in Settings. */
@Composable
fun AddSheet(model: AppModel, onPickFile: () -> Unit, onPickFolder: () -> Unit, onSettings: () -> Unit, onClose: () -> Unit) {
    BottomSheet(onClose, spacing = Arrangement.spacedBy(6.dp)) {
        ActionRow("Add a folder", "Every book in it joins your shelf, and so will new ones. $DOWNLOADS_NOTE", onClick = onPickFolder)
        ActionRow("Open a single book", "It stays on your shelf.", onClick = onPickFile)
        if (model.library.folders.isNotEmpty()) ActionRow("Look for new books", model.scanner.status, onClick = model.scanner::scan)
        ActionRow("Your folders, backup and sync", "In Settings.", onClick = onSettings)
    }
}

/** "at 15:03" today, else the day too. */
fun syncTime(millis: Long): String {
    val time = java.time.Instant.ofEpochMilli(millis).atZone(java.time.ZoneId.systemDefault())
    val clock = java.time.format.DateTimeFormatter.ofLocalizedTime(java.time.format.FormatStyle.SHORT).format(time)
    return if (time.toLocalDate() == java.time.LocalDate.now()) "at $clock"
    else "on ${java.time.format.DateTimeFormatter.ofLocalizedDate(java.time.format.FormatStyle.MEDIUM).format(time)}"
}

const val SYNC_NOTE =
    "Choose a folder that an app such as Syncthing keeps the same on each device. Recto keeps one small file there and never goes online itself."

/** Order, format and collections. */
@Composable
fun ArrangeSheet(model: AppModel, onClose: () -> Unit) {
    val view = model.view
    val formats = model.shelf?.formats.orEmpty()
    val collections = model.library.collections
    BottomSheet(onClose, spacing = Arrangement.spacedBy(4.dp)) {
        SectionTitle("Sort by")
        Chips { for (sort in Sort.entries) Chip(sort.label, view.sort == sort) { model.show(view.copy(sort = sort)) } }
        if (formats.size > 1 || view.format != null) {
            SectionTitle("Format")
            Chips {
                Chip("All", view.format == null) { model.show(view.copy(format = null)) }
                for (format in formats) Chip(format, view.format == format) { model.show(view.copy(format = format)) }
            }
        }
        if (collections.isNotEmpty()) {
            SectionTitle("Collections")
            for (collection in collections) {
                val count = collection.books.size
                Removable(collection.name, if (count == 1) "1 book" else "$count books", "Delete the collection ${collection.name}") {
                    if (view.show == Show.InCollection(collection.id)) model.show(view.copy(show = Show.All))
                    model.library.change { it.removeCollection(collection.id) }
                }
            }
        }
    }
}

/** What can be done with one book. */
@Composable
fun AboutSheet(book: ShelfBook, model: AppModel, onClose: () -> Unit) {
    var naming by remember { mutableStateOf(false) }
    val stats by produceState<BookStats?>(null, book.id, book.finished) { value = model.bookStats(book.id) }
    BottomSheet(onClose, spacing = Arrangement.spacedBy(2.dp)) {
        Words(shownTitle(book.title), Type.title, Modifier.semantics { heading() }, maxLines = 3)
        val series = book.series.takeIf { it.isNotEmpty() }?.let { name ->
            book.seriesIndex?.let { "$name, book ${if (it % 1f == 0f) it.toInt().toString() else it.toString()}" } ?: name
        }
        val details = listOf(book.author, series.orEmpty(), book.format).filter { it.isNotEmpty() }
        Words(details.joinToString("  ·  "), Type.small, Modifier.padding(top = 4.dp, bottom = 10.dp), palette.muted, maxLines = 3)
        stats?.let { BookReading(it) }
        Toggle("Finished", book.finished) { finished -> model.library.change { it.setFinished(book.id, finished) } }
        SectionTitle("Collections")
        for (collection in model.library.collections) {
            Toggle(collection.name, book.id in collection.books) { member ->
                model.library.change { it.setInCollection(collection.id, book.id, member) }
            }
        }
        if (naming) {
            NameField("Name of the collection") { name ->
                naming = false
                if (name.isNotBlank()) model.library.change { it.setInCollection(it.addCollection(name), book.id, true) }
            }
        } else {
            ActionRow("New collection") { naming = true }
        }
        // Books in a folder would come straight back.
        if (!book.inFolder) {
            ActionRow("Take off the shelf", "The file stays, and Recto remembers your place.") {
                model.forget(book)
                onClose()
            }
        }
    }
}

/** How this book was read: time, days, speed, and when it began and ended. */
@Composable
private fun BookReading(stats: BookStats) {
    val totals = stats.totals
    if (totals.seconds < 60 && stats.finishedAt == 0L) return
    val zone = java.time.ZoneId.systemDefault()
    val reading = listOfNotNull(
        "${duration(totals.seconds)} read".takeIf { totals.seconds >= 60 },
        (if (totals.days == 1L) "on 1 day" else "on ${totals.days} days").takeIf { totals.days > 0 },
    ).joinToString(" ") + (speedOf(totals.words, totals.wordSeconds)?.let { ", about $it words a minute" } ?: "")
    val started = stats.firstDay?.let { "Started ${shortDate(java.time.LocalDate.ofEpochDay(it))}" }
    val finished = stats.finishedAt.takeIf { it > 0 }?.let {
        "finished ${shortDate(java.time.Instant.ofEpochMilli(it).atZone(zone).toLocalDate())}"
    }
    Column(Modifier.padding(bottom = 10.dp).semantics(mergeDescendants = true) {}) {
        if (reading.isNotEmpty()) Words(reading.removePrefix(", ").replaceFirstChar { it.uppercase() }, Type.body)
        val dates = listOfNotNull(started, finished).joinToString(", ").replaceFirstChar { it.uppercase() }
        if (dates.isNotEmpty()) Words(dates, Type.small, Modifier.padding(top = 2.dp), palette.muted)
    }
}

@Composable
private fun SectionTitle(text: String) =
    Words(text, Type.small, Modifier.padding(top = 16.dp, bottom = 2.dp).semantics { heading() }, palette.muted)

@Composable
private fun Chips(content: @Composable () -> Unit) =
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) { content() }

/** A name with a button that asks once more before it removes it. */
@Composable
fun Removable(name: String, detail: String, action: String, onRemove: () -> Unit) {
    var asking by remember(name) { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Words(name, Type.body, maxLines = 1)
            Words(detail, Type.small, color = palette.muted, maxLines = 1)
        }
        if (asking) {
            TextButton("Keep") { asking = false }
            TextButton("Remove", Modifier.semantics { contentDescription = action }, onRemove)
        } else {
            IconButton(action, onClick = { asking = true }, draw = CloseIcon)
        }
    }
}

@Composable
private fun ColumnScope.NameField(label: String, onDone: (String) -> Unit) {
    var text by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    LaunchedEffect(focus) { focus.requestFocus() }
    BasicTextField(
        text, { text = it.take(60) },
        Modifier.fillMaxWidth().padding(vertical = 8.dp).focusRequester(focus).semantics { contentDescription = label },
        textStyle = Type.body.copy(color = palette.ink),
        singleLine = true,
        cursorBrush = SolidColor(palette.accent),
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { onDone(text) }),
    ) { field ->
        val shape = RoundedCornerShape(12.dp)
        Box(
            Modifier.fillMaxWidth().background(palette.paper, shape).border(1.dp, palette.line, shape).padding(horizontal = 16.dp, vertical = 14.dp),
        ) {
            if (text.isEmpty()) Words(label, Type.body, color = palette.muted)
            field()
        }
    }
    TextButton("Save", Modifier.align(Alignment.End)) { onDone(text) }
}
