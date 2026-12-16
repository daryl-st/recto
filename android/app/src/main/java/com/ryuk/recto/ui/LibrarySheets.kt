package com.ryuk.recto.ui

import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.Spacer
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.sp
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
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

/** One book: how it was read, and what can be done with it. */
@Composable
fun AboutSheet(book: ShelfBook, model: AppModel, onClose: () -> Unit) {
    var naming by remember { mutableStateOf(false) }
    val stats by produceState<BookStats?>(null, book.id, book.finished) { value = model.bookStats(book.id) }
    val colors = palette
    BottomSheet(onClose, spacing = Arrangement.spacedBy(0.dp)) {
        // The book.
        Row(Modifier.fillMaxWidth().padding(bottom = 24.dp), verticalAlignment = Alignment.Bottom) {
            Box(Modifier.width(92.dp).shadow(8.dp, RoundedCornerShape(6.dp), ambientColor = colors.ink.copy(alpha = 0.3f), spotColor = colors.ink.copy(alpha = 0.3f))) {
                Cover(book, model, 92.dp, Modifier.fillMaxWidth())
            }
            Column(Modifier.weight(1f).padding(start = 20.dp, bottom = 2.dp)) {
                Words(shownTitle(book.title), Type.title.copy(fontSize = 22.sp, lineHeight = 28.sp), Modifier.semantics { heading() }, maxLines = 3)
                if (book.author.isNotEmpty()) Words(book.author, Type.body, Modifier.padding(top = 4.dp), colors.muted, maxLines = 2)
                val series = book.series.takeIf { it.isNotEmpty() }?.let { name ->
                    book.seriesIndex?.let { "$name, book ${if (it % 1f == 0f) it.toInt().toString() else it.toString()}" } ?: name
                }
                val details = listOfNotNull(series, book.format.takeIf { it.isNotEmpty() })
                if (details.isNotEmpty()) Words(details.joinToString("  ·  "), Type.small, Modifier.padding(top = 8.dp), colors.muted, maxLines = 2)
            }
        }
        Where(book, stats)
        stats?.let { Figures(it) }
        // What can be done with it.
        Box(Modifier.padding(top = 20.dp).fillMaxWidth().height(1.dp).background(colors.line))
        Toggle("Finished", book.finished) { finished -> model.library.change { it.setFinished(book.id, finished) } }
        Words("Collections", Type.small, Modifier.padding(top = 12.dp, bottom = 10.dp).semantics { heading() }, colors.muted)
        if (naming) {
            NameField("Name of the collection") { name ->
                naming = false
                if (name.isNotBlank()) model.library.change { it.setInCollection(it.addCollection(name), book.id, true) }
            }
        } else {
            Chips {
                for (collection in model.library.collections) {
                    val member = book.id in collection.books
                    Chip(collection.name, member) { model.library.change { it.setInCollection(collection.id, book.id, !member) } }
                }
                Chip("+ New", false) { naming = true }
            }
        }
        // Books in a folder would come straight back.
        if (!book.inFolder) {
            ActionRow("Take off the shelf", "The file stays, and Recto remembers your place.", Modifier.padding(top = 12.dp)) {
                model.forget(book)
                onClose()
            }
        }
        Spacer(Modifier.height(8.dp))
    }
}

/** How far along the book is, or when it was finished and how long that took. */
@Composable
private fun Where(book: ShelfBook, stats: BookStats?) {
    val colors = palette
    val zone = java.time.ZoneId.systemDefault()
    val first = stats?.firstDay?.let { java.time.LocalDate.ofEpochDay(it) }
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(colors.paper).padding(18.dp)
            .semantics(mergeDescendants = true) {},
    ) {
        when {
            book.finished -> {
                val on = stats?.finishedAt?.takeIf { it > 0 }?.let { java.time.Instant.ofEpochMilli(it).atZone(zone).toLocalDate() }
                Words(if (on != null) "Finished on ${shortDate(on)}" else "Finished", Type.title)
                val last = listOfNotNull(on, stats?.lastDay?.let { java.time.LocalDate.ofEpochDay(it) }).maxOrNull()
                if (first != null && last != null) {
                    val span = java.time.temporal.ChronoUnit.DAYS.between(first, last) + 1
                    Words(
                        "Begun ${shortDate(first)}, " + if (span == 1L) "and read in a day" else "and read over ${spanOf(span)}",
                        Type.small, Modifier.padding(top = 4.dp), colors.muted,
                    )
                }
                Bar(1f, Modifier.padding(top = 14.dp))
            }
            book.openedAt == 0L || first == null && book.progress == 0f -> {
                Words("Not started yet", Type.title)
                Words("Your time with it shows here once you begin.", Type.small, Modifier.padding(top = 4.dp), colors.muted)
            }
            else -> {
                Row(verticalAlignment = Alignment.Bottom) {
                    Words(percent(book.progress), Type.display.copy(fontSize = 32.sp, lineHeight = 36.sp))
                    Words("read", Type.body, Modifier.padding(start = 6.dp, bottom = 4.dp), colors.muted)
                }
                Bar(book.progress, Modifier.padding(top = 12.dp))
                val left = stats?.let { timeLeft(it.totals.seconds, book.progress) }
                val line = listOfNotNull(
                    first?.let { "Begun ${shortDate(it)}" },
                    left?.let { "about ${duration(it)} to go at your pace" },
                ).joinToString(", ").replaceFirstChar { it.uppercase() }
                if (line.isNotEmpty()) Words(line, Type.small, Modifier.padding(top = 10.dp), colors.muted)
            }
        }
    }
}

/** "5 days", "3 weeks" or "4 months": how long a book was with the reader. */
private fun spanOf(days: Long) = when {
    days < 14 -> "$days days"
    days < 61 -> "${(days + 3) / 7} weeks"
    else -> "${(days + 15) / 30} months"
}

@Composable
private fun Bar(value: Float, modifier: Modifier) {
    val colors = palette
    Canvas(modifier.fillMaxWidth().height(6.dp).clearAndSetSemantics {}) {
        val r = CornerRadius(size.height / 2)
        drawRoundRect(colors.line, Offset.Zero, size, r)
        drawRoundRect(colors.accent, Offset.Zero, Size((size.width * value.coerceIn(0f, 1f)).coerceAtLeast(size.height), size.height), r)
    }
}

/**
 * Four figures from the same reading: the time, the days it was read on, the
 * time on such a day, and the speed. Each says plainly what it counts.
 */
@Composable
private fun Figures(stats: BookStats) {
    val totals = stats.totals
    if (totals.seconds < 60 || totals.days == 0L) return
    val speed = speedOf(totals)
    val figures = listOfNotNull(
        duration(totals.seconds) to "reading in all",
        "${totals.days}" to if (totals.days == 1L) "day you read it" else "days you read it",
        duration(totals.seconds / totals.days) to "on each of those days",
        speed?.let { "${it.perMinute}" to it.unit },
    )
    Column(Modifier.padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for (pair in figures.chunked(2)) {
            Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), Arrangement.spacedBy(10.dp)) {
                for ((number, meaning) in pair) {
                    Column(
                        Modifier.weight(1f).fillMaxHeight().clip(RoundedCornerShape(16.dp)).background(palette.paper)
                            .padding(horizontal = 16.dp, vertical = 14.dp).semantics(mergeDescendants = true) {},
                    ) {
                        Words(number, Type.title.copy(fontSize = 21.sp, lineHeight = 26.sp), maxLines = 1)
                        Words(meaning, Type.small, Modifier.padding(top = 2.dp), palette.muted, maxLines = 2)
                    }
                }
                if (pair.size == 1) Spacer(Modifier.weight(1f))
            }
        }
    }
}

/**
 * Time still to read, from the time spent so far and how far along it got,
 * once there is enough of both to go on.
 */
internal fun timeLeft(spent: Long, progress: Float): Long? =
    if (spent < 10 * 60 || progress < 0.03f || progress >= 1f) null else (spent * (1 - progress) / progress).toLong()

@Composable
private fun SectionTitle(text: String) =
    Words(text, Type.small, Modifier.padding(top = 16.dp, bottom = 2.dp).semantics { heading() }, palette.muted)

@Composable
private fun Chips(content: @Composable () -> Unit) =
    Row(Modifier.fillMaxWidth().sideways(), Arrangement.spacedBy(8.dp)) { content() }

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
