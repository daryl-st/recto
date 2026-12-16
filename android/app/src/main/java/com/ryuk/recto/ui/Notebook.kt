package com.ryuk.recto.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import androidx.compose.ui.platform.LocalContext
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.ryuk.recto.core.Annotation
import com.ryuk.recto.core.MarkedBook

private enum class Kind(val label: String) { All("All"), Highlights("Highlights"), Notes("Notes"), Bookmarks("Bookmarks") }

private fun Kind.keeps(annotation: Annotation) = when (this) {
    Kind.All -> true
    Kind.Highlights -> !annotation.isBookmark
    Kind.Notes -> annotation.note.isNotEmpty()
    Kind.Bookmarks -> annotation.isBookmark
}

/** Highlights, notes and bookmarks of every book, a book at a time. */
@Composable
fun Notebook(model: AppModel, onClose: () -> Unit) {
    BackHandler(onBack = onClose)
    LaunchedEffect(Unit) { model.readNotebook() }
    val books = model.notebook
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    val export = rememberExport(model, 0, "Recto notes")
    var kind by rememberSaveable { mutableStateOf(Kind.All) }
    // Books folded away, and books opened past their first few.
    var folded by rememberSaveable { mutableStateOf(emptySet<Long>()) }
    var opened by rememberSaveable { mutableStateOf(emptySet<Long>()) }
    var searching by rememberSaveable { mutableStateOf(false) }
    var query by rememberSaveable { mutableStateOf("") }
    BackHandler(searching) { searching = false; query = "" }
    val context = LocalContext.current
    var quoting by remember { mutableStateOf<Quote?>(null) }
    quoting?.let { QuoteSheet(it) { quoting = null } }
    Column(Modifier.fillMaxSize().background(palette.paper).padding(top = insets.calculateTopPadding())) {
        if (searching) {
            SearchBar(query, "Search your notes", { query = it }) { searching = false; query = "" }
        } else {
            PageTop("Notes") {
                if (!books.isNullOrEmpty()) {
                    IconButton("Search your notes", onClick = { searching = true }, draw = SearchIcon)
                    TextButton("Save all", onClick = export)
                }
            }
        }
        if (books == null) return@Column
        if (books.isEmpty()) {
            Empty()
            return@Column
        }
        val words = query.trim()
        val shown = books
            .map { book -> book to book.annotations.filter { kind.keeps(it) && (words.isEmpty() || it.matches(book, words)) } }
            .filter { it.second.isNotEmpty() }
            // The books with the newest notes first.
            .sortedByDescending { (_, marks) -> marks.maxOf { it.createdAt } }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = insets.calculateBottomPadding() + DOCK_ROOM)) {
            if (words.isEmpty()) item("summary") { Summary(books) }
            item("kinds") {
                Row(Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 4.dp).sideways(), Arrangement.spacedBy(8.dp)) {
                    for (choice in Kind.entries) Chip(choice.label, kind == choice) { kind = choice }
                }
            }
            if (shown.isEmpty()) {
                item("none") {
                    Words(if (words.isEmpty()) "None yet." else "No notes with “$words”.", Type.body, Modifier.padding(top = 24.dp, start = 4.dp), palette.muted)
                }
            }
            for ((book, marks) in shown) {
                val isFolded = book.id in folded
                item("book ${book.id}", contentType = "book") {
                    BookHeading(book, marks.size, isFolded, model) {
                        folded = if (isFolded) folded - book.id else folded + book.id
                    }
                }
                if (isFolded) continue
                // While searching, everything found shows.
                val all = book.id in opened || words.isNotEmpty()
                val first = if (all) marks else marks.take(FIRST)
                items(first, key = { "mark ${it.id}" }, contentType = { if (it.isBookmark) "bookmark" else "highlight" }) { mark ->
                    Box(Modifier.animateItem(switchSpec(), switchSpec(), switchSpec())) {
                        val actions = Actions(
                            open = { model.open(mark) },
                            copy = { copy(context, mark, book) },
                            share = {
                                quoting = if (mark.isBookmark) null else Quote(mark.quote, book.title, book.author, mark.note)
                                if (mark.isBookmark) share(context, mark, book)
                            },
                            remove = { model.remove(mark) },
                        )
                        if (mark.isBookmark) Bookmark(mark, actions) else Highlight(mark, actions)
                    }
                }
                if (marks.size > FIRST && words.isEmpty()) {
                    item("more ${book.id}") {
                        TextButton(if (all) "Show fewer" else "Show all ${marks.size}", Modifier.padding(start = 0.dp)) {
                            opened = if (all) opened - book.id else opened + book.id
                        }
                    }
                }
            }
        }
    }
}

/** How many of each kind, in one line. */
@Composable
private fun Summary(books: List<MarkedBook>) {
    val all = books.flatMap { it.annotations }
    val bookmarks = all.count { it.isBookmark }
    val notes = all.count { it.note.isNotEmpty() }
    val highlights = all.size - bookmarks
    fun count(n: Int, one: String, many: String) = if (n == 1) "1 $one" else "$n $many"
    val parts = listOfNotNull(
        count(highlights, "highlight", "highlights").takeIf { highlights > 0 },
        count(notes, "note", "notes").takeIf { notes > 0 },
        count(bookmarks, "bookmark", "bookmarks").takeIf { bookmarks > 0 },
    )
    val said = when (parts.size) {
        0 -> ""
        1 -> parts[0]
        else -> parts.dropLast(1).joinToString(", ") + " and " + parts.last()
    }
    Words("$said in ${count(books.size, "book", "books")}", Type.body, Modifier.padding(start = 4.dp, top = 4.dp), palette.muted)
}

/** A book's cover, name and count; touching it folds the book's notes away or opens them. */
@Composable
private fun BookHeading(book: MarkedBook, count: Int, isFolded: Boolean, model: AppModel, onToggle: () -> Unit) {
    val turn by animateFloatAsState(if (isFolded) -90f else 0f, switchSpec(), label = "fold")
    val muted = palette.muted
    Row(
        Modifier
            .fillMaxWidth()
            .padding(top = 22.dp, bottom = 8.dp)
            .clip(RoundedCornerShape(12.dp))
            .clickable(role = Role.Button, onClickLabel = if (isFolded) "Show notes" else "Hide notes", onClick = onToggle)
            .semantics { heading(); stateDescription = if (isFolded) "Hidden" else "Shown" }
            .padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CoverOf(book.id, book.title, model, 40.dp, Modifier.width(40.dp), shape = RoundedCornerShape(4.dp))
        Column(Modifier.weight(1f).padding(start = 14.dp, end = 8.dp)) {
            Words(shownTitle(book.title), Type.title, maxLines = 2)
            val by = listOfNotNull(book.author.takeIf { it.isNotEmpty() }, "$count").joinToString("  ·  ")
            Words(by, Type.small, Modifier.padding(top = 2.dp), muted, maxLines = 1)
        }
        Canvas(Modifier.size(16.dp).rotate(turn).clearAndSetSemantics {}) { DownIcon(muted) }
    }
}

/** What can be done with a note. */
private class Actions(val open: () -> Unit, val copy: () -> Unit, val share: () -> Unit, val remove: () -> Unit)

/** A passage on a card tinted like its highlighter, the note below it, and where it is. */
@Composable
private fun Highlight(mark: Annotation, actions: Actions) {
    val colors = palette
    val marker = colors.markers[mark.color.toInt().coerceIn(colors.markers.indices)]
    val kind = if (mark.note.isNotEmpty()) "note" else "highlight"
    Held(kind, actions, Modifier.padding(vertical = 5.dp)) { menu ->
        Column(
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(14.dp))
                .background(marker.copy(alpha = if (colors.isDark) 0.16f else 0.22f))
                .padding(horizontal = 16.dp, vertical = 14.dp),
        ) {
            val quote = mark.quote.replace('\n', ' ').replace("\uFFFC", "").trim()
            if (quote.isNotEmpty()) Words(quote, Type.body.copy(fontFamily = Type.title.fontFamily), maxLines = 6)
            if (mark.note.isNotEmpty()) {
                Box(Modifier.padding(vertical = 10.dp).fillMaxWidth().height(1.dp).background(marker.copy(alpha = 0.5f)))
                Words(mark.note, Type.body, maxLines = 10)
            }
            Place(mark, Modifier.padding(top = 10.dp))
            menu()
        }
    }
}

/** A bookmark: a ribbon, the first words after it, and where it is. */
@Composable
private fun Bookmark(mark: Annotation, actions: Actions) {
    val accent = palette.accent
    Held("bookmark", actions, Modifier.padding(vertical = 5.dp)) { menu ->
        Column(Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 8.dp)) {
            Row(verticalAlignment = Alignment.Top) {
                Canvas(Modifier.padding(top = 2.dp).size(width = 14.dp, height = 18.dp).clearAndSetSemantics {}) { BookmarkedIcon(accent) }
                Column(Modifier.padding(start = 14.dp)) {
                    val quote = mark.quote.replace('\n', ' ').replace("\uFFFC", "").trim()
                    // Pages without text are known by their place alone.
                    if (quote.isNotEmpty()) Words(if (quote.last() in ".!?…") quote else "$quote…", Type.body.copy(fontFamily = Type.title.fontFamily), maxLines = 2)
                    Place(mark, Modifier.padding(top = 4.dp))
                }
            }
            menu()
        }
    }
}

/** The chapter, how far into the book, and the day it was made. */
@Composable
private fun Place(mark: Annotation, modifier: Modifier) {
    val day = java.time.Instant.ofEpochMilli(mark.createdAt).atZone(java.time.ZoneId.systemDefault()).toLocalDate()
    val place = listOf(quiet(mark.section), percent(mark.progress), day.format(DAY)).filter { it.isNotEmpty() }
    Words(place.joinToString("  ·  "), Type.small, modifier, palette.muted, maxLines = 1)
}

/** Chapter names set in capitals, said in the ordinary way. */
internal fun quiet(name: String): String {
    val letters = name.filter { it.isLetter() }
    if (letters.length < 4 || letters != letters.uppercase()) return name
    var first = true
    return name.lowercase().split(" ").joinToString(" ") { word ->
        val bare = word.trim('.', ',', ':', ';', '(', ')', '"', '“', '”')
        val said = when {
            // Roman numerals stay as they are.
            bare.isNotEmpty() && ROMAN.matches(bare) -> word.uppercase()
            !first && bare in SMALL_WORDS -> word
            else -> word.replaceFirstChar { it.titlecase() }
        }
        // The first word after a chapter's number starts with a capital too.
        if (bare.isNotEmpty() && !ROMAN.matches(bare)) first = false
        said
    }
}

private val ROMAN = Regex("^m{0,3}(cm|cd|d?c{0,3})(xc|xl|l?x{0,3})(ix|iv|v?i{0,3})$")
private val SMALL_WORDS = setOf("a", "an", "the", "and", "but", "or", "nor", "of", "in", "on", "at", "to", "by", "for", "with", "from", "as")

private val DAY = java.time.format.DateTimeFormatter.ofPattern("d MMM", java.util.Locale.getDefault())

/**
 * Opens on a touch. Pressing and holding shows what else can be done, in
 * place; removing asks once more. [content] is given the menu to show where it fits.
 */
@Composable
private fun Held(kind: String, actions: Actions, modifier: Modifier, content: @Composable (menu: @Composable () -> Unit) -> Unit) {
    val haptics = LocalHapticFeedback.current
    var holding by remember { mutableStateOf(false) }
    var asking by remember { mutableStateOf(false) }
    Box(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .combinedClickable(
                role = Role.Button, onLongClickLabel = "More",
                onClick = { if (holding) { holding = false; asking = false } else actions.open() },
                onLongClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                    holding = true
                },
            )
            .semantics {
                customActions = listOf(
                    CustomAccessibilityAction("Copy") { actions.copy(); true },
                    CustomAccessibilityAction("Share") { actions.share(); true },
                    CustomAccessibilityAction("Remove $kind") { actions.remove(); true },
                )
            }
            .animateContentSize(tween(200)),
    ) {
        content {
            AnimatedVisibility(holding, enter = fadeIn(tween(160)) + expandVertically(tween(200)), exit = fadeOut(tween(120)) + shrinkVertically(tween(180))) {
                Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (asking) {
                        Words("Remove this $kind?", Type.small, Modifier.weight(1f), palette.ink)
                        TextButton("Keep") { asking = false; holding = false }
                        TextButton("Remove", onClick = actions.remove)
                    } else {
                        TextButton("Copy") { actions.copy(); holding = false }
                        TextButton("Share") { actions.share(); holding = false }
                        Spacer(Modifier.weight(1f))
                        TextButton("Remove") { asking = true }
                    }
                }
            }
        }
    }
}

/** The passage and note, and the book they come from, as plain text. */
private fun said(mark: Annotation, book: MarkedBook): String {
    val quote = mark.quote.replace("\uFFFC", "").trim()
    val source = listOf(shownTitle(book.title), book.author).filter(String::isNotBlank).joinToString(", ")
    return listOf(quote, mark.note.trim(), if (source.isEmpty()) "" else "— $source").filter(String::isNotEmpty).joinToString("\n\n")
}

private fun copy(context: Context, mark: Annotation, book: MarkedBook) {
    context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("", said(mark, book)))
}

private fun share(context: Context, mark: Annotation, book: MarkedBook) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, said(mark, book))
    runCatching { context.startActivity(Intent.createChooser(send, null)) }
}

/** Whether the passage, note, chapter or book has all of [words], whatever their case. */
private fun Annotation.matches(book: MarkedBook, words: String): Boolean {
    val haystack = listOf(quote, note, section, book.title, book.author).joinToString("\n")
    return words.split(Regex("\\s+")).all { haystack.contains(it, ignoreCase = true) }
}

@Composable
private fun Empty() {
    val muted = palette.muted
    Column(Modifier.fillMaxSize().padding(40.dp), Arrangement.Center, Alignment.CenterHorizontally) {
        Canvas(Modifier.size(40.dp).clearAndSetSemantics {}) { NotesIcon(muted) }
        Spacer(Modifier.height(16.dp))
        Words("Nothing here yet", Type.title, align = TextAlign.Center)
        Words(
            "While reading, press and hold a word to highlight a passage or write a note. They all gather here.",
            Type.body, Modifier.padding(top = 8.dp).heightIn(min = 48.dp), muted, align = TextAlign.Center,
        )
    }
}

/** Notes shown for each book before "Show all". */
private const val FIRST = 3
