package io.github.daryl_st.recto.ui

import android.content.ClipData
import android.content.ClipboardManager
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.daryl_st.recto.data.ReadingStyle
import io.github.daryl_st.recto.data.Settings
import io.github.daryl_st.recto.data.ThemeChoice
import io.github.daryl_st.recto.layout.Mark
import io.github.daryl_st.recto.layout.Page
import io.github.daryl_st.recto.layout.ReadingFont
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.filter

private enum class Sheet { Contents, Appearance }

/** What was found or selected on the reading page. */
private class Surface(val marks: Marks?, val finder: BookFinder?, val selecting: Selecting)

/** [margins] surround the text; the same values produced the page layout. */
@Composable
fun ReaderScreen(
    reader: Reader?,
    marks: Marks?,
    finder: BookFinder?,
    settings: Settings,
    margins: PaddingValues,
    chrome: Boolean,
    onChrome: (Boolean) -> Unit,
    onBack: () -> Unit,
    onExport: () -> Unit,
) {
    var sheet by remember { mutableStateOf<Sheet?>(null) }
    var isSearching by remember { mutableStateOf(false) }
    var noting by remember { mutableStateOf<Selection?>(null) }
    val results = rememberLazyListState()
    val selecting = remember(reader) { Selecting() }
    val surface = Surface(marks, finder, selecting)
    val haptics = LocalHapticFeedback.current
    val clipboard = LocalContext.current.getSystemService(ClipboardManager::class.java)
    // A new layout moves the text away from under the handles.
    LaunchedEffect(reader?.current?.format) { selecting.clear() }
    BackHandler(selecting.isActive) { selecting.clear() }
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    Box(Modifier.fillMaxSize().background(palette.paper)) {
        val page = reader?.current
        if (reader != null && page?.format?.continuous == true) {
            ScrollView(reader, surface, margins, chrome, onChrome)
        } else if (reader != null && page != null) {
            val left = with(density) { margins.calculateStartPadding(direction).toPx() }
            val top = with(density) { margins.calculateTopPadding().toPx() }
            selecting.viewport = remember(reader, left, top) {
                object : Viewport {
                    override fun visible() = listOfNotNull(reader.current?.let { Shown(it, Offset(left, top)) })
                    override suspend fun advance(direction: Int, step: Int): Boolean {
                        val here = reader.current?.chapter
                        val there = if (direction > 0) reader.next else reader.previous
                        return step == HOLD && there?.chapter == here && reader.turn(direction)
                    }
                }
            }
            PageTurner(
                reader.previous, page, reader.next,
                onTurn = {
                    selecting.clear()
                    onChrome(false)
                    reader.turn(it)
                },
                onTap = { position -> reader.current?.let { touch(it, position - Offset(left, top), reader, surface, chrome) } == true },
                onMiddleTap = { onChrome(!chrome) },
                gestures = Modifier.selecting(selecting, haptics) { onChrome(false) },
            ) { PageView(it, reader, surface, margins, isCurrent = it === page) }
        } else if (reader?.failed == true) {
            Words(
                "There is nothing to read in this book.", Type.body, Modifier.align(Alignment.Center), palette.muted,
            )
        }

        if (page != null) {
            val height = with(density) { margins.calculateTopPadding().toPx() + page.format.height + margins.calculateBottomPadding().toPx() }
            SelectionLayer(
                selecting, height, with(density) { (margins.calculateTopPadding() - 8.dp).toPx() }, marks,
                onNote = { noting = it },
                onCopy = {
                    clipboard.setPrimaryClip(ClipData.newPlainText("", reader.text(it.chapter, it.start, it.end)))
                    selecting.clear()
                },
                onSearch = {
                    finder?.look(reader.text(it.chapter, it.start, it.end).lineSequence().first().take(100))
                    selecting.clear()
                    isSearching = true
                },
            )
        }
        if (finder != null && !chrome && !selecting.isActive) {
            FoundBar(finder, Modifier.align(Alignment.BottomCenter).padding(bottom = margins.calculateBottomPadding() - PAGE_BOTTOM + 8.dp)) {
                isSearching = true
            }
        }

        AnimatedVisibility(
            chrome || reader?.failed == true, Modifier.align(Alignment.TopCenter),
            enter = fadeIn(tween(160)) + slideInVertically(tween(220)) { -it / 4 },
            exit = fadeOut(tween(120)) + slideOutVertically(tween(180)) { -it / 4 },
        ) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .background(palette.surface)
                    .padding(top = margins.calculateTopPadding() - PAGE_TOP, start = 8.dp, end = 8.dp)
                    .height(60.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton("Back to library", onClick = onBack, draw = BackIcon)
                Words(
                    reader?.info?.title.orEmpty(), Type.label, Modifier.weight(1f).padding(horizontal = 8.dp),
                    maxLines = 1, align = TextAlign.Center,
                )
                if (page != null) {
                    IconButton("Search this book", onClick = { isSearching = true }, draw = SearchIcon)
                    IconButton("Contents, highlights and bookmarks", onClick = { sheet = Sheet.Contents }, draw = ContentsIcon)
                }
                Box(
                    Modifier
                        .size(48.dp)
                        .clip(CircleShape)
                        .clickable(role = Role.Button) { sheet = Sheet.Appearance }
                        .semantics { contentDescription = "Text and theme" },
                    Alignment.Center,
                ) { Words("Aa", Type.title, Modifier.clearAndSetSemantics {}) }
            }
        }
        if (reader != null && page != null) {
            AnimatedVisibility(
                chrome, Modifier.align(Alignment.BottomCenter),
                enter = fadeIn(tween(160)) + slideInVertically(tween(220)) { it / 4 },
                exit = fadeOut(tween(120)) + slideOutVertically(tween(180)) { it / 4 },
            ) {
                Scrubber(
                    reader, page, marks,
                    Modifier.padding(bottom = margins.calculateBottomPadding() - PAGE_BOTTOM),
                )
            }
        }
    }
    if (reader != null && finder != null) {
        AnimatedVisibility(isSearching, enter = fadeIn(tween(160)), exit = fadeOut(tween(120))) {
            BookSearch(finder, reader, results, onClose = { isSearching = false }) {
                isSearching = false
                onChrome(false)
            }
        }
    }
    noting?.let { selection ->
        val old = marks?.all?.firstOrNull { it.id == selection.editing }
        NoteSheet(old?.quote ?: reader?.text(selection.chapter, selection.start, selection.end).orEmpty(), old?.note.orEmpty()) { note ->
            if (note.isNotBlank() || old != null) marks?.highlight(selection, note = note)
            noting = null
            selecting.clear()
        }
    }
    when (sheet) {
        Sheet.Contents -> reader?.let {
            ContentsSheet(it, marks, onExport, onClose = { sheet = null }, onChosen = { sheet = null; onChrome(false) })
        }
        Sheet.Appearance -> AppearanceSheet(settings) { sheet = null }
        null -> {}
    }
}

/** Frames at the edge before a held selection turns the page. */
private const val HOLD = 30

/** Returns true if the tap meant something on the page, rather than the page itself. */
private fun touch(page: Page, point: Offset, reader: Reader, surface: Surface, chrome: Boolean): Boolean {
    if (surface.selecting.selection != null) {
        surface.selecting.clear()
        return true
    }
    if (chrome) return false
    page.linkAt(point.x, point.y)?.let {
        reader.follow(it)
        return true
    }
    val offset = page.offsetNear(point.x, point.y) ?: return false
    // The nearest offset may be the one after the letter that was touched.
    val mark = surface.marks?.let { it.highlightAt(page.chapter, offset) ?: it.highlightAt(page.chapter, offset - 1) } ?: return false
    val start = mark.start.toInt()
    val end = mark.end.toInt()
    if (page.areas(start, end).none { it.contains(point.x, point.y) }) return false
    surface.selecting.selection = Selection(page.chapter, start, end, mark.id)
    return true
}

/** Space between the safe area and the text, above and below. */
val PAGE_TOP = 24.dp
val PAGE_BOTTOM = 48.dp

@Composable
private fun PageView(page: Page, reader: Reader, surface: Surface, margins: PaddingValues, isCurrent: Boolean) {
    val colors = palette
    val semantics = if (isCurrent) {
        Modifier.semantics {
            contentDescription = page.text
            customActions = listOf(
                CustomAccessibilityAction("Next page") { reader.turn(1) },
                CustomAccessibilityAction("Previous page") { reader.turn(-1) },
                CustomAccessibilityAction("Bookmark") { surface.marks?.toggleBookmark(page); true },
            )
        }
    } else {
        Modifier.clearAndSetSemantics {}
    }
    Box(Modifier.fillMaxSize().background(colors.paper).then(semantics)) {
        PageContent(page, reader, surface, Modifier.fillMaxSize().padding(margins))
        if (surface.marks?.bookmarksOn(page)?.isNotEmpty() == true) {
            Ribbon(Modifier.align(Alignment.TopEnd).padding(end = margins.calculateEndPadding(LocalLayoutDirection.current)), margins.calculateTopPadding() - 12.dp)
        }
        Row(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .padding(
                    start = margins.calculateStartPadding(LocalLayoutDirection.current),
                    end = margins.calculateStartPadding(LocalLayoutDirection.current),
                    bottom = margins.calculateBottomPadding() - PAGE_BOTTOM + 14.dp,
                )
                .clearAndSetSemantics {},
        ) {
            Words(reader.title(page), Type.small, Modifier.weight(1f).padding(end = 16.dp), colors.muted, maxLines = 1)
            Words(percent(reader.progress(page)), Type.small, color = colors.muted)
        }
    }
}

@Composable
private fun PageContent(page: Page, reader: Reader, surface: Surface, modifier: Modifier) {
    val colors = palette
    val marks = marksOn(page, surface)
    var bitmaps by remember(page) { mutableStateOf(reader.ready(page.images)) }
    LaunchedEffect(page) {
        for (image in page.images) {
            if (image !in bitmaps) reader.picture(image)?.let { bitmaps = bitmaps + (image to it) }
        }
    }
    Box(modifier.drawBehind { drawIntoCanvas { page.drawMarks(it.nativeCanvas, marks) } }) {
        // A layer of its own, so that it is not drawn again when marks change.
        Box(
            Modifier.fillMaxSize().graphicsLayer().drawBehind {
                val images = bitmaps
                drawIntoCanvas {
                    page.draw(it.nativeCanvas, colors.ink.toArgb(), colors.muted.toArgb(), colors.accent.toArgb(), images)
                }
                reader.onDrawn()
            },
        )
    }
}

/** Bottom to top: highlights, what was searched for, and the selection. */
@Composable
private fun marksOn(page: Page, surface: Surface): List<Mark> {
    val colors = palette
    val highlights = surface.marks?.on(page).orEmpty().filter { !it.isBookmark }
    val hits = surface.finder?.on(page).orEmpty()
    val current = surface.finder?.let { it.hits.getOrNull(it.current) }
    // Pages without any of the selection have nothing to do while it changes.
    val selection by remember(page, surface.selecting) {
        derivedStateOf { surface.selecting.selection?.takeIf { it.chapter == page.chapter && it.start < page.end && it.end > page.start } }
    }
    return remember(page, colors, highlights, hits, current, selection) {
        val strength = if (colors.isDark) 0.36f else 0.42f
        buildList {
            for (highlight in highlights) {
                if (highlight.id == selection?.editing) continue
                val color = colors.markers[highlight.color.toInt().coerceIn(colors.markers.indices)]
                val line = if (highlight.note.isEmpty()) 0 else color.toArgb()
                add(Mark(page.areas(highlight.start.toInt(), highlight.end.toInt()), color.copy(alpha = strength).toArgb(), line))
            }
            for (hit in hits) {
                val areas = page.areas(hit.start.toInt(), hit.end.toInt())
                add(Mark(areas, colors.accent.copy(alpha = if (hit === current) 0.4f else 0.16f).toArgb()))
            }
            selection?.let { add(Mark(page.areas(it.start, it.end), colors.accent.copy(alpha = 0.28f).toArgb())) }
        }
    }
}

/** Hangs over the top edge of a bookmarked page. */
@Composable
private fun Ribbon(modifier: Modifier, height: Dp) {
    val color = palette.accent
    Canvas(modifier.size(width = 14.dp, height = height)) {
        val notch = size.width / 2
        drawPath(
            Path().apply {
                lineTo(size.width, 0f)
                lineTo(size.width, size.height)
                lineTo(size.width / 2, size.height - notch)
                lineTo(0f, size.height)
                close()
            },
            color,
        )
    }
}

/** One long column of tiles. New chapters join at either end while reading. */
@Composable
private fun ScrollView(reader: Reader, surface: Surface, margins: PaddingValues, chrome: Boolean, onChrome: (Boolean) -> Unit) {
    val density = LocalDensity.current
    // A jump starts a new list at the target.
    key(reader.jumps) {
        val tiles = reader.tiles
        val state = rememberSaveable(reader.jumps, saver = LazyListState.Saver) {
            val page = reader.current
            LazyListState(
                tiles.indexOfFirst { it === page }.coerceAtLeast(0),
                page?.yOf(reader.position.offset.toInt()) ?: 0,
            )
        }
        val latest by rememberUpdatedState(tiles)
        LaunchedEffect(state) {
            snapshotFlow { state.layoutInfo.visibleItemsInfo.firstOrNull { it.offset + it.size > 0 } }
                .drop(1)
                .collect { item ->
                    val tile = latest.firstOrNull { it.key == item?.key } ?: return@collect
                    reader.scrolledTo(tile, (-(item?.offset ?: 0)).coerceAtLeast(0))
                }
        }
        LaunchedEffect(state) {
            snapshotFlow { state.isScrollInProgress }.filter { it }.collect { onChrome(false) }
        }
        val isChrome by rememberUpdatedState(chrome)
        val left = margins.calculateStartPadding(LocalLayoutDirection.current)
        val leftPixels = with(density) { left.toPx() }
        val haptics = LocalHapticFeedback.current
        val viewport = remember(state, leftPixels) {
            object : ScrollingViewport {
                override fun visible() = state.layoutInfo.let { info ->
                    info.visibleItemsInfo.mapNotNull { item ->
                        val tile = latest.firstOrNull { it.key == item.key } ?: return@mapNotNull null
                        Shown(tile, Offset(leftPixels, (item.offset - info.viewportStartOffset).toFloat()))
                    }
                }

                override suspend fun advance(direction: Int, step: Int): Boolean {
                    state.scrollBy(direction * with(density) { 5.dp.toPx() })
                    return false
                }
            }
        }
        surface.selecting.viewport = viewport
        val latestSurface by rememberUpdatedState(surface)
        // Touches belong to the whole view: a piece of text may scroll away
        // while it is being selected from.
        Box(
            Modifier
                .fillMaxSize()
                .pointerInput(viewport) {
                    detectTapGestures(onLongPress = {}) { position ->
                        val shown = viewport.visible().lastOrNull { it.origin.y <= position.y }
                        if (shown == null || !touch(shown.page, position - shown.origin, reader, latestSurface, isChrome)) onChrome(!isChrome)
                    }
                }
                .selecting(surface.selecting, haptics) { onChrome(false) },
        ) {
            LazyColumn(
                Modifier.fillMaxSize(), state,
                contentPadding = PaddingValues(vertical = margins.calculateTopPadding()),
                userScrollEnabled = !surface.selecting.isHeld,
            ) {
                items(tiles, key = { it.key }) { tile ->
                    Box(
                        Modifier
                            .fillMaxWidth()
                            .height(with(density) { tile.height.toDp() })
                            .graphicsLayer()
                            .semantics { contentDescription = tile.text },
                    ) {
                        PageContent(tile, reader, surface, Modifier.fillMaxSize().padding(horizontal = left))
                        for (bookmark in surface.marks?.bookmarksOn(tile).orEmpty()) {
                            val y = with(density) { tile.yOf(bookmark.start.toInt()).toDp() }
                            Ribbon(Modifier.align(Alignment.TopEnd).padding(top = y, end = 6.dp), 22.dp)
                        }
                    }
                }
            }
        }
    }
}

/** Unique within one layout. */
private val Page.key get() = "$chapter:$start"

@Composable
private fun Scrubber(reader: Reader, page: Page, marks: Marks?, modifier: Modifier) {
    val progress = reader.progress()
    val title = reader.title(page)
    val onSeek = reader::seek
    var dragged by remember { mutableFloatStateOf(-1f) }
    val shown = if (dragged >= 0) dragged else progress
    val colors = palette
    Column(Modifier.fillMaxWidth().background(colors.surface).then(modifier).padding(horizontal = 28.dp, vertical = 12.dp)) {
        Row(Modifier.padding(top = 4.dp)) {
            Words(title, Type.small, Modifier.weight(1f).padding(end = 16.dp), colors.muted, maxLines = 1)
            Words(percent(shown), Type.small, color = colors.muted)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Canvas(
                Modifier
                    .weight(1f)
                    .height(48.dp)
                    .semantics {
                        contentDescription = "Place in book"
                        progressBarRangeInfo = ProgressBarRangeInfo(progress, 0f..1f)
                        setProgress { onSeek(it); true }
                    }
                    .pointerInput(Unit) {
                        awaitEachGesture {
                            fun at(x: Float) = (x / size.width).coerceIn(0f, 1f)
                            val down = awaitFirstDown()
                            down.consume()
                            dragged = at(down.position.x)
                            while (true) {
                                val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                                dragged = at(change.position.x)
                                change.consume()
                                if (!change.pressed) {
                                    onSeek(dragged)
                                    break
                                }
                            }
                            dragged = -1f
                        }
                    },
            ) {
                val y = size.height / 2
                val x = size.width * shown
                drawLine(colors.line, Offset(0f, y), Offset(size.width, y), 3.dp.toPx(), StrokeCap.Round)
                drawLine(colors.accent, Offset(0f, y), Offset(x, y), 3.dp.toPx(), StrokeCap.Round)
                drawCircle(colors.accent, (if (dragged >= 0) 10.dp else 7.dp).toPx(), Offset(x, y))
            }
            val isMarked = marks?.bookmarksOn(page)?.isNotEmpty() == true
            IconButton(
                if (isMarked) "Remove bookmark" else "Bookmark this page", Modifier.padding(start = 12.dp).offset(x = 12.dp),
                color = if (isMarked) colors.accent else colors.ink, onClick = { marks?.toggleBookmark(page) },
                draw = if (isMarked) BookmarkedIcon else BookmarkIcon,
            )
        }
        reader.origin?.let { origin ->
            TextButton("Back to where you were, ${percent(reader.progress(origin))}", Modifier.align(Alignment.CenterHorizontally), reader::goBack)
        }
    }
}

@Composable
private fun AppearanceSheet(settings: Settings, onClose: () -> Unit) {
    val style = settings.style
    var more by rememberSaveable { mutableStateOf(false) }
    // No shade over the page, so changes can be judged live.
    BottomSheet(onClose, scrim = Color.Transparent) {
        Stepper("Text size", "${style.textSize}", ReadingStyle.TEXT_SIZES, style.textSize) {
            settings.choose(style.copy(textSize = it))
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
            for (font in ReadingFont.entries) {
                val assets = LocalContext.current.assets
                val family = remember(font) { FontFamily(font.load(assets)) }
                Choice(font.label, style.font == font, palette.paper, Modifier.weight(1f), { settings.choose(style.copy(font = font)) }) {
                    Words("Aa", Type.title.copy(fontFamily = family), Modifier.clearAndSetSemantics {})
                }
            }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
            for (choice in ThemeChoice.entries) {
                val colors = paletteFor(choice)
                Choice(choice.name, settings.theme == choice, colors.paper, Modifier.weight(1f), { settings.choose(choice) }) {
                    Words("Aa", Type.title, Modifier.clearAndSetSemantics {}, colors.ink)
                }
            }
        }
        AnimatedVisibility(more) {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Stepper("Line spacing", "${style.spacing + 1}", ReadingStyle.SPACINGS, style.spacing) {
                    settings.choose(style.copy(spacing = it))
                }
                Stepper("Margins", "${style.margins + 1}", ReadingStyle.MARGINS, style.margins) {
                    settings.choose(style.copy(margins = it))
                }
                Toggle("Scroll instead of turning pages", style.scroll) { settings.choose(style.copy(scroll = it)) }
                Toggle("Keep the book's own layout", style.bookStyle) { settings.choose(style.copy(bookStyle = it)) }
            }
        }
        TextButton(if (more) "Less" else "More", Modifier.align(Alignment.CenterHorizontally)) { more = !more }
    }
}

/** One of a row of samples, with its name below. */
@Composable
private fun Choice(
    label: String,
    chosen: Boolean,
    background: Color,
    modifier: Modifier,
    onClick: () -> Unit,
    sample: @Composable () -> Unit,
) {
    val shape = RoundedCornerShape(12.dp)
    Column(modifier.clip(shape).selectable(chosen, role = Role.RadioButton, onClick = onClick), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            Modifier
                .fillMaxWidth()
                .height(54.dp)
                .clip(shape)
                .background(background)
                .border(if (chosen) 2.dp else 1.dp, if (chosen) palette.accent else palette.line, shape),
            Alignment.Center,
        ) { sample() }
        Words(label, Type.small, Modifier.padding(vertical = 6.dp), if (chosen) palette.ink else palette.muted, maxLines = 1)
    }
}
