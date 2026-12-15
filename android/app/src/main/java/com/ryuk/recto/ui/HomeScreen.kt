package com.ryuk.recto.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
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
import androidx.compose.ui.unit.sp
import androidx.compose.ui.graphics.Shape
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
    val actions = LibraryActions(
        pickFile = onPickFile,
        pickFolder = onPickFolder,
        backUp = { backUp.launch("Recto backup ${LocalDate.now()}.json") },
        // File managers disagree about what kind of file this is.
        restore = { restore.launch(arrayOf("application/json", "text/*", "application/octet-stream")) },
        bringOver = { app ->
            if (app == Migration.App.KOReader) {
                if (model.library.folders.isEmpty()) foreignFolder.launch(null) else model.bringOver(app, null)
            } else {
                backupOf = app
                // Their backups have endings of their own that no file manager knows.
                foreignBackup.launch(arrayOf("*/*"))
            }
        },
        chooseSync = { syncFolder.launch(null) },
    )
    // The dock steps aside while a list is scrolled down, and comes back when it is scrolled up.
    var docked by remember { mutableStateOf(true) }
    val hiding = remember {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                if (available.y < -6f) docked = false else if (available.y > 6f) docked = true
                return Offset.Zero
            }
        }
    }
    LaunchedEffect(model.page) { docked = true }
    Box(Modifier.fillMaxSize().nestedScroll(hiding)) {
    Column(Modifier.fillMaxSize().background(palette.paper).padding(top = insets.calculateTopPadding())) {
        PageTop("Recto") {
            IconButton("Search your books", onClick = { model.page = HomePage.Search }, draw = SearchIcon)
            IconButton("Settings", onClick = { model.page = HomePage.Settings }, draw = SettingsIcon)
        }
        if (model.library.books.isNullOrEmpty()) {
            Empty(model, onPickFile, onPickFolder, actions.restore) { sheet = HomeSheet.Add }
        } else {
            LazyVerticalGrid(
                GridCells.Adaptive(96.dp),
                contentPadding = PaddingValues(start = 24.dp, end = 24.dp, top = 12.dp, bottom = insets.calculateBottomPadding() + DOCK_ROOM),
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
            HomePage.Settings -> SettingsPage(model, actions, onClose)
        }
    }
    val hasBooks = !model.library.books.isNullOrEmpty()
    Dock(model, docked && (hasBooks || model.page != HomePage.Shelf), onAdd = { sheet = HomeSheet.Add }.takeIf { model.page == HomePage.Shelf && hasBooks })
    }
    // KOReader's notes were not in the library's folders, so ask where they are.
    LaunchedEffect(model.askForFolder) {
        if (model.askForFolder == null) return@LaunchedEffect
        model.askForFolder = null
        model.message = Message("Choose the folder with your books, or KOReader's own folder.")
        foreignFolder.launch(null)
    }
    when (val open = sheet) {
        HomeSheet.Add -> AddSheet(model, { close(); onPickFile() }, { close(); onPickFolder() }, { close(); model.page = HomePage.Settings }, close)
        HomeSheet.Arrange -> ArrangeSheet(model, close)
        is HomeSheet.About -> {
            val book = model.library.books?.firstOrNull { it.id == open.book }
            if (book == null) LaunchedEffect(open) { close() } else AboutSheet(book, model, close)
        }
        null -> {}
    }
}

/** A page's name, with what can be done on it at the end. */
@Composable
fun PageTop(title: String, actions: @Composable RowScope.() -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(start = 24.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Words(title, Type.title.copy(fontSize = 24.sp, lineHeight = 30.sp), Modifier.weight(1f).semantics { heading() })
        actions()
    }
}

/** Room left at the end of a list, so that its last lines can scroll out from under the dock. */
val DOCK_ROOM = 112.dp

/**
 * The three places of the home screen, floating at the bottom, and a button
 * that adds books beside it on the shelf.
 */
@Composable
private fun BoxScope.Dock(model: AppModel, shown: Boolean, onAdd: (() -> Unit)?) {
    val visible = shown && model.page in listOf(HomePage.Shelf, HomePage.Notebook, HomePage.Reading)
    val bottom = WindowInsets.safeDrawing.asPaddingValues().calculateBottomPadding()
    val colors = palette
    AnimatedVisibility(
        visible, Modifier.align(Alignment.BottomCenter).padding(bottom = bottom + 14.dp),
        enter = fadeIn(tween(180)) + slideInVertically(tween(260)) { it / 2 },
        exit = fadeOut(tween(140)) + slideOutVertically(tween(220)) { it / 2 },
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Row(
                Modifier
                    .shadow(10.dp, CircleShape, ambientColor = colors.ink.copy(alpha = 0.25f), spotColor = colors.ink.copy(alpha = 0.25f))
                    .clip(CircleShape)
                    .background(colors.surface)
                    .border(1.dp, colors.line, CircleShape)
                    .padding(5.dp)
                    .selectableGroup(),
            ) {
                for ((label, page, icon) in listOf(Triple("Shelf", HomePage.Shelf, ShelfIcon), Triple("Notes", HomePage.Notebook, NotesIcon), Triple("Reading", HomePage.Reading, ReadingIcon))) {
                    val chosen = model.page == page
                    val tint by animateColorAsState(if (chosen) colors.accent.copy(alpha = 0.14f) else Color.Transparent, tween(200), label = "dock")
                    val ink by animateColorAsState(if (chosen) colors.accent else colors.muted, tween(200), label = "dock ink")
                    Column(
                        Modifier
                            .width(78.dp)
                            .clip(CircleShape)
                            .background(tint)
                            .selectable(chosen, role = Role.Tab) { model.page = page }
                            .padding(vertical = 7.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Canvas(Modifier.size(22.dp)) { icon(ink) }
                        Words(label, Type.small.copy(fontWeight = if (chosen) FontWeight.Medium else FontWeight.Normal), Modifier.padding(top = 2.dp), ink)
                    }
                }
            }
            AnimatedVisibility(onAdd != null, enter = fadeIn(tween(160)) + scaleIn(tween(200), 0.6f), exit = fadeOut(tween(120)) + scaleOut(tween(160), 0.6f)) {
                Box(
                    Modifier
                        .padding(start = 12.dp)
                        .size(60.dp)
                        .shadow(10.dp, CircleShape, ambientColor = colors.accent.copy(alpha = 0.4f), spotColor = colors.accent.copy(alpha = 0.4f))
                        .clip(CircleShape)
                        .background(colors.accent)
                        .clickable(role = Role.Button, onClickLabel = "Add books") { onAdd?.invoke() }
                        .semantics { contentDescription = "Add books" },
                    Alignment.Center,
                ) { Canvas(Modifier.size(22.dp)) { PlusIcon(colors.onAccent) } }
            }
        }
    }
}

@Composable
private fun Empty(model: AppModel, onPickFile: () -> Unit, onPickFolder: () -> Unit, onRestore: () -> Unit, onManage: () -> Unit) {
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
        if (folder == null) TextButton("Restore a backup", onClick = onRestore)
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
            // A handful of books needs no filters.
            if (model.library.books.orEmpty().size >= 8 || collections.isNotEmpty() || shelf.view.isFiltered) {
                Row(Modifier.weight(1f).sideways(), Arrangement.spacedBy(8.dp)) {
                    val choices = listOf("All" to Show.All, "Reading" to Show.Reading, "Unread" to Show.Unread, "Finished" to Show.Finished) +
                        collections.map { it.name to Show.InCollection(it.id) }
                    for ((label, show) in choices) {
                        Chip(label, model.view.show == show) { model.show(model.view.copy(show = show)) }
                    }
                }
            } else {
                Words(books(shelf.count), Type.body, Modifier.weight(1f), palette.muted)
            }
            IconButton("Sort and filter", Modifier.padding(start = 4.dp), onClick = onArrange, draw = ArrangeIcon)
        }
        model.scanner.status?.let { Words(it, Type.small, Modifier.padding(top = 2.dp), palette.muted, maxLines = 1) }
    }
}

private fun books(count: Int) = if (count == 1) "1 book" else "$count books"

@Composable
private fun Continue(book: ShelfBook, model: AppModel, coverModifier: @Composable (Long) -> Modifier, onAbout: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).book("Continue reading", { model.open(book) }, onAbout),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(book, model, 112.dp, coverModifier(book.id).width(112.dp))
        Column(Modifier.padding(start = 22.dp, end = 4.dp)) {
            Words("Continue reading", Type.small, Modifier.padding(bottom = 6.dp), palette.muted)
            Words(shownTitle(book.title), Type.title, maxLines = 3)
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
        Cover(book, model, 98.dp, coverModifier(book.id).fillMaxWidth(), showsState = true)
        Words(shownTitle(book.title), Type.label, Modifier.padding(top = 8.dp), maxLines = 2)
        // Grouped by author, the group says it already.
        if (model.view.sort != Sort.Author && book.author.isNotEmpty()) {
            Words(book.author, Type.small, Modifier.padding(top = 2.dp), palette.muted, maxLines = 1)
        }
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

/**
 * [width] is about how wide it will be drawn. With [showsState], how far it
 * was read is a line along the bottom, and a finished book has a tick.
 */
@Composable
fun Cover(book: ShelfBook, model: AppModel, width: Dp, modifier: Modifier, showsState: Boolean = false) {
    val pixels = with(LocalDensity.current) { width.roundToPx() }
    val saved = model.covers.saved[book.id]
    var bitmap by remember(book.id) { mutableStateOf(model.covers.ready(book.id, pixels)) }
    LaunchedEffect(book.id, saved) { if (bitmap == null) bitmap = model.covers.load(book.id, pixels) }
    val colors = palette
    Box(modifier.aspectRatio(0.68f).clip(CoverShape)) {
        val shown = bitmap
        if (shown != null) {
            Image(remember(shown) { shown.asImageBitmap() }, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            // White pages glare in the dark.
            if (colors.isDark) Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.18f)))
        } else {
            val cloth = CLOTH[(book.title.hashCode() and Int.MAX_VALUE) % CLOTH.size]
            Box(Modifier.fillMaxSize().background(cloth).padding(12.dp).clearAndSetSemantics {}) {
                Words(shownTitle(book.title), Type.label.copy(fontFamily = Type.title.fontFamily), color = Color(0xFFFFF6E9), maxLines = 6)
            }
        }
        if (showsState && book.finished) {
            Box(
                Modifier.align(Alignment.TopEnd).padding(6.dp).size(22.dp).clip(CircleShape).background(colors.accent)
                    .semantics { contentDescription = "Finished" },
                Alignment.Center,
            ) { Canvas(Modifier.size(14.dp)) { CheckIcon(colors.onAccent) } }
        } else if (showsState && book.openedAt > 0) {
            Box(
                Modifier.align(Alignment.BottomStart).fillMaxWidth().height(4.dp).background(Color.Black.copy(alpha = 0.35f))
                    .semantics { contentDescription = "${percent(book.progress)} read" },
            ) {
                Box(Modifier.fillMaxWidth(book.progress.coerceIn(0.02f, 1f)).fillMaxHeight().background(colors.accent))
            }
        }
    }
}

/** A book's cover from its id alone, at [ratio] (width over height), cropped to fit. */
@Composable
fun CoverOf(id: Long, title: String, model: AppModel, width: Dp, modifier: Modifier, ratio: Float = 0.68f, shape: Shape = CoverShape) {
    val pixels = with(LocalDensity.current) { width.roundToPx() }
    val saved = model.covers.saved[id]
    var bitmap by remember(id) { mutableStateOf(model.covers.ready(id, pixels)) }
    LaunchedEffect(id, saved) { if (bitmap == null) bitmap = model.covers.load(id, pixels) }
    val colors = palette
    Box(modifier.aspectRatio(ratio).clip(shape).clearAndSetSemantics {}) {
        val shown = bitmap
        if (shown != null) {
            Image(remember(shown) { shown.asImageBitmap() }, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            if (colors.isDark) Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.18f)))
        } else {
            val cloth = CLOTH[(title.hashCode() and Int.MAX_VALUE) % CLOTH.size]
            if (width < 56.dp) {
                // Too small for a title: its first letter, like a monogram.
                Box(Modifier.fillMaxSize().background(cloth), Alignment.Center) {
                    Words(shownTitle(title).trimStart().take(1).uppercase(), Type.title, color = Color(0xFFFFF6E9))
                }
            } else {
                Box(Modifier.fillMaxSize().background(cloth).padding(8.dp)) {
                    Words(shownTitle(title), Type.small.copy(fontFamily = Type.title.fontFamily), color = Color(0xFFFFF6E9), maxLines = 5)
                }
            }
        }
    }
}

/** Titles as some files give them, less what only a catalog needs. */
fun shownTitle(title: String) = title.replace(CATALOG, "").ifBlank { title }

private val CATALOG = Regex("""^The Project Gutenberg e-?book,?\s*(#\d+:\s*|of\s+)""", RegexOption.IGNORE_CASE)

/** Book-cloth colors for books without a cover. */
private val CLOTH = listOf(0xFF7C3B26, 0xFF5B5A34, 0xFF2F5350, 0xFF6B4A2B, 0xFF5E3347, 0xFF3D4A63).map { Color(it) }

fun percent(progress: Float) = "${(progress * 100).toInt()}%"
