package com.ryuk.recto.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridItemSpanScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.ryuk.recto.core.ShelfBook
import com.ryuk.recto.data.Migration
import com.ryuk.recto.data.Show
import com.ryuk.recto.data.Sort
import java.time.LocalDate

val CoverShape = RoundedCornerShape(topStart = 3.dp, bottomStart = 3.dp, topEnd = 8.dp, bottomEnd = 8.dp)

private sealed interface HomeSheet {
    data object Add : HomeSheet
    data object Arrange : HomeSheet
    data class About(val book: Long) : HomeSheet
}

private val FullWidth: LazyGridItemSpanScope.() -> GridItemSpan = { GridItemSpan(maxLineSpan) }

@Composable
fun HomeScreen(model: AppModel, coverModifier: @Composable (Long) -> Modifier, onPickFile: () -> Unit, onPickFolder: () -> Unit) {
    val shelf = model.shelf ?: return
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    var sheet by remember { mutableStateOf<HomeSheet?>(null) }
    Box(Modifier.fillMaxSize().background(palette.paper)) {
        if (model.library.books.isNullOrEmpty()) {
            Empty(model, onPickFile, onPickFolder) { sheet = HomeSheet.Add }
        } else {
            LazyVerticalGrid(
                GridCells.Adaptive(96.dp),
                contentPadding = PaddingValues(
                    start = 24.dp, end = 24.dp,
                    top = insets.calculateTopPadding() + 28.dp, bottom = insets.calculateBottomPadding() + 104.dp,
                ),
                horizontalArrangement = Arrangement.spacedBy(20.dp),
                verticalArrangement = Arrangement.spacedBy(24.dp),
            ) {
                shelf.current?.let { book ->
                    item("current", FullWidth) { Continue(book, model, coverModifier) { sheet = HomeSheet.About(book.id) } }
                }
                item("header", FullWidth) { Header(model) { sheet = HomeSheet.Arrange } }
                shelf.groups.forEachIndexed { index, group ->
                    if (group.title != null) {
                        item("group ${group.title}", FullWidth) {
                            Words(
                                group.title, Type.body.copy(fontFamily = Type.title.fontFamily),
                                Modifier.padding(top = if (index == 0) 0.dp else 8.dp).semantics { heading() }, palette.muted, maxLines = 1,
                            )
                        }
                    }
                    items(group.books, key = { it.id }, contentType = { "book" }) { book ->
                        Shelved(book, model, coverModifier) { sheet = HomeSheet.About(book.id) }
                    }
                }
                if (shelf.count == 0 && shelf.view.isFiltered) {
                    item("none", FullWidth) { Words("No books here.", Type.body, color = palette.muted) }
                }
            }
            // Keeps the clock readable over covers.
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(insets.calculateTopPadding() + 16.dp)
                    .background(Brush.verticalGradient(0.6f to palette.paper.copy(alpha = 0.94f), 1f to palette.paper.copy(alpha = 0f))),
            )
            // Books fade out beneath the button instead of meeting a hard bar.
            Box(
                Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .background(Brush.verticalGradient(listOf(palette.paper.copy(alpha = 0f), palette.paper)))
                    .padding(top = 32.dp, bottom = insets.calculateBottomPadding() + 20.dp),
                Alignment.Center,
            ) { PrimaryButton("Add books") { sheet = HomeSheet.Add } }
        }
    }
    AnimatedContent(
        model.page, transitionSpec = { fadeIn(tween(160)) togetherWith fadeOut(tween(120)) }, label = "page",
    ) { page ->
        val onClose = { model.page = HomePage.Shelf }
        when (page) {
            HomePage.Shelf -> {}
            HomePage.Search -> LibrarySearch(model, onClose)
            HomePage.Notebook -> Notebook(model, onClose)
            HomePage.Reading -> ReadingPage(model, onClose)
        }
    }
    val close = { sheet = null }
    val backUp = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { it?.let(model::backUp) }
    val restore = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { it?.let(model::restore) }
    var backupOf by rememberSaveable { mutableStateOf<Migration.App?>(null) }
    val foreignBackup = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val app = backupOf
        if (uri != null && app != null) model.bringOver(app, uri)
    }
    val foreignFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
        tree?.let { model.bringOver(Migration.App.KOReader, it) }
    }
    val syncFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree -> tree?.let(model.sync::choose) }
    // KOReader's notes were not in the library's folders, so ask where they are.
    LaunchedEffect(model.askForFolder) {
        if (model.askForFolder == null) return@LaunchedEffect
        model.askForFolder = null
        model.message = Message("Choose the folder with your books, or KOReader's own folder.")
        foreignFolder.launch(null)
    }
    when (val open = sheet) {
        HomeSheet.Add -> AddSheet(
            model, { close(); onPickFile() }, { close(); onPickFolder() },
            { close(); backUp.launch("Recto backup ${LocalDate.now()}.json") },
            // File managers disagree about what kind of file this is.
            { close(); restore.launch(arrayOf("application/json", "text/*", "application/octet-stream")) },
            { app ->
                // The sheet would hide what came of it.
                close()
                if (app == Migration.App.KOReader) {
                    if (model.library.folders.isEmpty()) foreignFolder.launch(null) else model.bringOver(app, null)
                } else {
                    backupOf = app
                    // Their backups have endings of their own that no file manager knows.
                    foreignBackup.launch(arrayOf("*/*"))
                }
            },
            { close(); syncFolder.launch(null) },
            close,
        )
        HomeSheet.Arrange -> ArrangeSheet(model, close)
        is HomeSheet.About -> {
            val book = model.library.books?.firstOrNull { it.id == open.book }
            if (book == null) LaunchedEffect(open) { close() } else AboutSheet(book, model, close)
        }
        null -> {}
    }
}

@Composable
private fun Empty(model: AppModel, onPickFile: () -> Unit, onPickFolder: () -> Unit, onManage: () -> Unit) {
    val status = model.scanner.status
    val folder = model.library.folders.firstOrNull()
    Column(
        Modifier.fillMaxSize().padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Words("Recto", Type.display)
        Spacer(Modifier.height(12.dp))
        Words(
            when {
                status != null -> "$status…"
                folder != null -> "There are no books in ${folder.name} yet."
                else -> "Choose the folder where you keep your books.\nThey stay where they are."
            },
            Type.body, color = palette.muted, align = TextAlign.Center,
        )
        if (status != null) return@Column
        Spacer(Modifier.height(32.dp))
        if (folder == null) PrimaryButton("Choose a folder", onClick = onPickFolder) else PrimaryButton("Add books", onClick = onManage)
        TextButton("Open a single book", Modifier.padding(top = 8.dp), onPickFile)
        if (folder == null) TextButton("Restore a backup", onClick = onManage)
        if (folder == null) {
            Words(DOWNLOADS_NOTE, Type.small, Modifier.padding(top = 20.dp), palette.muted, align = TextAlign.Center)
        }
    }
}

/** Android 11 and later refuse to share these, with no explanation. */
const val DOWNLOADS_NOTE = "Android doesn't let apps use the whole Downloads folder. A folder inside it works."

@Composable
private fun Header(model: AppModel, onArrange: () -> Unit) {
    val shelf = model.shelf ?: return
    val collections = model.library.collections
    Column {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                Words("On your shelf", Type.title, Modifier.semantics { heading() })
                model.scanner.status?.let { Words(it, Type.small, Modifier.padding(top = 2.dp), palette.muted, maxLines = 1) }
            }
            IconButton("Reading", onClick = { model.page = HomePage.Reading }, draw = ReadingIcon)
            IconButton("Notes", onClick = { model.page = HomePage.Notebook }, draw = NotesIcon)
            IconButton("Search your books", onClick = { model.page = HomePage.Search }, draw = SearchIcon)
            IconButton("Sort and filter", onClick = onArrange, draw = ArrangeIcon)
        }
        // A handful of books needs no filters.
        if (model.library.books.orEmpty().size >= 8 || collections.isNotEmpty() || shelf.view.isFiltered) {
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                val choices = listOf("All" to Show.All, "Reading" to Show.Reading, "Unread" to Show.Unread, "Finished" to Show.Finished) +
                    collections.map { it.name to Show.InCollection(it.id) }
                for ((label, show) in choices) {
                    Chip(label, model.view.show == show) { model.show(model.view.copy(show = show)) }
                }
            }
        }
    }
}

@Composable
private fun Continue(book: ShelfBook, model: AppModel, coverModifier: @Composable (Long) -> Modifier, onAbout: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).book("Continue reading", { model.open(book) }, onAbout),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(book, model, 136.dp, coverModifier(book.id).width(136.dp))
        Column(Modifier.padding(start = 22.dp, end = 4.dp)) {
            Words(book.title, Type.title.copy(fontSize = Type.title.fontSize * 1.2f, lineHeight = Type.title.lineHeight * 1.2f), maxLines = 4)
            if (book.author.isNotEmpty()) {
                Words(book.author, Type.label, Modifier.padding(top = 6.dp), palette.muted, maxLines = 2)
            }
            Progress(book.progress, Modifier.padding(top = 20.dp))
            Words("${percent(book.progress)} read", Type.small, Modifier.padding(top = 8.dp), palette.muted)
        }
    }
}

@Composable
private fun Shelved(book: ShelfBook, model: AppModel, coverModifier: @Composable (Long) -> Modifier, onAbout: () -> Unit) {
    Column(Modifier.clip(RoundedCornerShape(8.dp)).book("Read", { model.open(book) }, onAbout)) {
        Cover(book, model, 98.dp, coverModifier(book.id).fillMaxWidth())
        Words(book.title, Type.label, Modifier.padding(top = 8.dp), maxLines = 2)
        val state = if (book.finished) "Finished" else if (book.openedAt > 0) percent(book.progress) else ""
        Words(state.ifEmpty { if (model.view.sort == Sort.Author) "" else book.author }, Type.small, Modifier.padding(top = 2.dp), palette.muted, maxLines = 1)
    }
}

@Composable
private fun Modifier.book(action: String, onOpen: () -> Unit, onAbout: () -> Unit): Modifier {
    val haptics = LocalHapticFeedback.current
    return combinedClickable(onClickLabel = action, onLongClickLabel = "Book options", onClick = onOpen, onLongClick = {
        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
        onAbout()
    })
}

@Composable
private fun Progress(value: Float, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(3.dp).clip(RoundedCornerShape(2.dp)).background(palette.line).clearAndSetSemantics {}) {
        Box(Modifier.fillMaxWidth(value.coerceIn(0f, 1f)).height(3.dp).background(palette.accent))
    }
}

/** [width] is about how wide it will be drawn. */
@Composable
fun Cover(book: ShelfBook, model: AppModel, width: Dp, modifier: Modifier) {
    val pixels = with(LocalDensity.current) { width.roundToPx() }
    val saved = model.covers.saved[book.id]
    var bitmap by remember(book.id) { mutableStateOf(model.covers.ready(book.id, pixels)) }
    LaunchedEffect(book.id, saved) { if (bitmap == null) bitmap = model.covers.load(book.id, pixels) }
    Box(modifier.aspectRatio(0.68f).clip(CoverShape)) {
        val shown = bitmap
        if (shown != null) {
            Image(remember(shown) { shown.asImageBitmap() }, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        } else {
            val cloth = CLOTH[(book.title.hashCode() and Int.MAX_VALUE) % CLOTH.size]
            Box(Modifier.fillMaxSize().background(cloth).padding(12.dp).clearAndSetSemantics {}) {
                Words(book.title, Type.label.copy(fontFamily = Type.title.fontFamily), color = Color(0xFFFFF6E9), maxLines = 6)
            }
        }
    }
}

/** Book-cloth colors for books without a cover. */
private val CLOTH = listOf(0xFF7C3B26, 0xFF5B5A34, 0xFF2F5350, 0xFF6B4A2B, 0xFF5E3347, 0xFF3D4A63).map { Color(it) }

fun percent(progress: Float) = "${(progress * 100).toInt()}%"
