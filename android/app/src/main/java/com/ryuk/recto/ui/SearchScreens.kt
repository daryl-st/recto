package com.ryuk.recto.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.ryuk.recto.core.Hit
import com.ryuk.recto.core.ShelfBook
import com.ryuk.recto.data.BookHits
import com.ryuk.recto.data.Search

/** Back, what to look for, and clear. */
@Composable
private fun SearchBar(query: String, hint: String, onChange: (String) -> Unit, onClose: () -> Unit) {
    // The finder only knows the text; the cursor lives here.
    var field by remember { mutableStateOf(TextFieldValue(query, TextRange(0, query.length))) }
    val focus = remember { FocusRequester() }
    val keyboard = LocalFocusManager.current
    LaunchedEffect(focus) { if (query.isEmpty()) focus.requestFocus() }
    Row(Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        IconButton("Back", onClick = onClose, draw = BackIcon)
        BasicTextField(
            field,
            {
                field = it.copy(text = it.text.take(200))
                onChange(field.text)
            },
            Modifier.weight(1f).padding(horizontal = 12.dp).focusRequester(focus).semantics { contentDescription = hint },
            textStyle = Type.title.copy(color = palette.ink),
            singleLine = true,
            cursorBrush = SolidColor(palette.accent),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { keyboard.clearFocus() }),
        ) { inner ->
            Box {
                if (field.text.isEmpty()) Words(hint, Type.title, color = palette.muted, maxLines = 1)
                inner()
            }
        }
        if (field.text.isNotEmpty()) {
            IconButton("Clear", onClick = {
                field = TextFieldValue("")
                onChange("")
                focus.requestFocus()
            }, draw = CloseIcon)
        }
    }
}

@Composable
private fun Remark(text: String) =
    Words(text, Type.body, Modifier.fillMaxWidth().padding(horizontal = 40.dp, vertical = 40.dp), palette.muted, align = TextAlign.Center)

@Composable
private fun Snippet(hit: Hit, modifier: Modifier) {
    val strong = SpanStyle(palette.accent, fontWeight = FontWeight.Bold)
    Words(
        buildAnnotatedString {
            // A cut sentence says so at either end.
            val before = hit.before.trimStart()
            if (before.firstOrNull()?.let { it.isLowerCase() || it in ",;:)" } == true || (before.isEmpty() && hit.found.firstOrNull()?.isLowerCase() == true)) append("…")
            append(before)
            withStyle(strong) { append(hit.found) }
            val after = hit.after.trimEnd()
            append(after)
            if (after.lastOrNull()?.let { it !in ".!?…\"”’)" } != false) append("…")
        },
        Type.body.copy(fontFamily = Type.title.fontFamily), modifier, maxLines = 3,
    )
}

/** Search inside the open book. [list] keeps its place between visits. */
@Composable
fun BookSearch(finder: BookFinder, reader: OpenBook, list: LazyListState, onClose: () -> Unit, onChosen: () -> Unit) {
    BackHandler(onBack = onClose)
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    Column(Modifier.fillMaxSize().background(palette.paper).padding(top = insets.calculateTopPadding())) {
        SearchBar(finder.query, "Search this book", { finder.look(it) }, onClose)
        val hits = finder.hits
        if (finder.isFruitless) Remark("“${finder.query.trim()}” isn’t in this book.")
        LaunchedEffect(finder.query) { if (finder.current < 0) list.scrollToItem(0) }
        LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(bottom = insets.calculateBottomPadding() + 24.dp)) {
            if (hits.isNotEmpty()) {
                item("count") {
                    Words(
                        when {
                            finder.isCut -> "The first ${hits.size} places"
                            finder.isSearching -> "${hits.size} places so far"
                            hits.size == 1 -> "1 place"
                            else -> "${hits.size} places"
                        },
                        Type.small, Modifier.padding(horizontal = 28.dp, vertical = 6.dp), palette.muted,
                    )
                }
            }
            itemsIndexed(hits) { index, hit ->
                val before = hits.getOrNull(index - 1)
                Column(
                    Modifier
                        .fillMaxWidth()
                        .clickable(role = Role.Button) { finder.goTo(index); onChosen() }
                        .padding(horizontal = 28.dp, vertical = 11.dp),
                ) {
                    if (before?.chapter != hit.chapter) {
                        val title = reader.chapterTitle(hit.chapter.toInt())
                        if (title.isNotEmpty()) Words(title, Type.small, Modifier.padding(top = 6.dp, bottom = 8.dp).semantics { heading() }, palette.muted, maxLines = 1)
                    }
                    Snippet(hit, Modifier)
                }
            }
        }
    }
}

/** Steps through the places that were found, below the page. */
@Composable
fun FoundBar(finder: BookFinder, modifier: Modifier, onList: () -> Unit) {
    val current = finder.current
    if (current < 0) return
    Row(
        modifier.clip(CircleShape).background(palette.surface).border(1.dp, palette.line, CircleShape).padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val first = current == 0
        val last = current == finder.hits.lastIndex
        IconButton("Previous place", color = if (first) palette.line else palette.ink, onClick = { finder.goTo(current - 1) }, draw = UpIcon)
        Box(Modifier.heightIn(min = 48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onList).padding(horizontal = 10.dp), Alignment.Center) {
            Words("${current + 1} of ${finder.hits.size}${if (finder.isCut) "+" else ""}", Type.label)
        }
        IconButton("Next place", color = if (last) palette.line else palette.ink, onClick = { finder.goTo(current + 1) }, draw = DownIcon)
        IconButton("Close search", onClick = finder::clear, draw = CloseIcon)
    }
}

/** Search across the shelf. */
@Composable
fun LibrarySearch(model: AppModel, onClose: () -> Unit) {
    BackHandler(onBack = onClose)
    val finder = model.finder
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    val list = rememberLazyListState()
    Column(Modifier.fillMaxSize().background(palette.paper).padding(top = insets.calculateTopPadding())) {
        SearchBar(finder.query, "Search your books", finder::look, onClose)
        if (finder.isFruitless) Remark("“${finder.query.trim()}” isn’t in any of your books.")
        if (finder.query.isBlank()) Remark("Titles, authors, and every word in your books.")
        LaunchedEffect(finder.query) { if (list.firstVisibleItemIndex > 0) list.scrollToItem(0) }
        LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(bottom = insets.calculateBottomPadding() + 24.dp)) {
            items(finder.books, key = { "title ${it.id}" }) { Named(it, model) }
            items(finder.texts, key = { "text ${it.book.id}" }) { Quoted(it, finder.query, model) }
            if (finder.isSearching && finder.query.isNotBlank()) {
                item("busy") { Words("Looking through your books…", Type.small, Modifier.padding(horizontal = 28.dp, vertical = 16.dp), palette.muted) }
            } else if (finder.hasMore) {
                item("more") { TextButton("Look in more books", Modifier.padding(horizontal = 4.dp), finder::more) }
            }
        }
    }
}

/** A book whose title or author matches. */
@Composable
private fun Named(book: ShelfBook, model: AppModel) {
    Row(
        Modifier.fillMaxWidth().clickable(role = Role.Button) { model.open(book) }.padding(horizontal = 28.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(book, model, 44.dp, Modifier.width(44.dp))
        Column(Modifier.padding(start = 16.dp)) {
            Words(book.title, Type.body.copy(fontFamily = Type.title.fontFamily), maxLines = 2)
            if (book.author.isNotEmpty()) Words(book.author, Type.small, Modifier.padding(top = 2.dp), palette.muted, maxLines = 1)
        }
    }
}

/** The first places found in a book's text. */
@Composable
private fun Quoted(found: BookHits, query: String, model: AppModel) {
    Column(Modifier.fillMaxWidth().padding(top = 18.dp)) {
        Row(Modifier.padding(horizontal = 28.dp, vertical = 4.dp)) {
            Words(shownTitle(found.book.title), Type.label, Modifier.weight(1f).padding(end = 12.dp).semantics { heading() }, palette.muted, maxLines = 1)
            val count = if (found.count >= Search.MANY) "${Search.MANY}+" else "${found.count}"
            Words("$count found", Type.small, color = palette.muted)
        }
        for (hit in found.hits) {
            Snippet(
                hit,
                Modifier
                    .fillMaxWidth()
                    .clickable(role = Role.Button) { model.open(found.book, hit.place, query) }
                    .padding(horizontal = 28.dp, vertical = 10.dp),
            )
        }
    }
}
