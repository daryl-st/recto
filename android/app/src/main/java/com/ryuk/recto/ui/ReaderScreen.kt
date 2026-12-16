package com.ryuk.recto.ui

import kotlinx.coroutines.delay
import androidx.compose.runtime.produceState
import android.os.SystemClock
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.foundation.gestures.animateScrollBy
import android.content.ClipData
import android.content.ClipboardManager
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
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
import androidx.compose.foundation.layout.heightIn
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
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.Brush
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
import androidx.compose.ui.platform.LocalWindowInfo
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
import com.ryuk.recto.core.Definition
import com.ryuk.recto.data.Lookup
import com.ryuk.recto.data.ReadingStyle
import com.ryuk.recto.data.Settings
import com.ryuk.recto.data.ThemeChoice
import com.ryuk.recto.layout.ImageItem
import com.ryuk.recto.layout.Mark
import com.ryuk.recto.layout.Page
import com.ryuk.recto.layout.BundledFont
import com.ryuk.recto.layout.OwnFont
import com.ryuk.recto.layout.Stretch
import com.ryuk.recto.speech.Narrator
import com.ryuk.recto.speech.ReadAloud
import com.ryuk.recto.speech.Sentence
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.filter
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

private enum class Sheet { Contents, Appearance }

/** What was found or selected on the reading page. */
class Surface(
    val marks: Marks?,
    val finder: BookFinder?,
    val selecting: Selecting,
    /** Pages to turn without a touch: 1 for the next, -1 for the previous. */
    val turns: Flow<Int> = emptyFlow(),
    val narrator: Narrator? = null,
    val auto: AutoScroll = AutoScroll(),
    /** Lets a screen reader choose text on a page, as touching cannot. */
    val onChooseText: (chapter: Int, passages: List<com.ryuk.recto.speech.Passage>) -> Unit = { _, _ -> },
    /** Shows a picture on the whole screen. */
    val onPicture: (ImageItem) -> Unit = {},
)

/** [margins] surround the text; the same values produced the page layout. */
@Composable
fun ReaderScreen(
    open: OpenBook?,
    marks: Marks?,
    finder: BookFinder?,
    lookup: Lookup,
    settings: Settings,
    keys: PageKeys,
    aloud: ReadAloud,
    bedtime: Bedtime,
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
    val reader = open as? Reader
    val fixed = open as? PageReader
    val selecting = remember(open) { Selecting() }
    var picture by remember(open) { mutableStateOf<ImageItem?>(null) }
    var defining by remember(open) { mutableStateOf<List<Definition>?>(null) }
    var whoIs by remember(open) { mutableStateOf<Named?>(null) }
    var quoting by remember(open) { mutableStateOf<Quote?>(null) }
    val auto = remember(open) { AutoScroll(settings::scrollSpeed) }
    var choosing by remember(open) { mutableStateOf<Pair<Int, List<com.ryuk.recto.speech.Passage>>?>(null) }
    val surface = Surface(marks, finder, selecting, keys.turns, aloud.narrator, auto, onChooseText = { chapter, passages -> choosing = chapter to passages }) { picture = it }
    val haptics = LocalHapticFeedback.current
    val clipboard = LocalContext.current.getSystemService(ClipboardManager::class.java)
    // A new layout moves the text away from under the handles.
    LaunchedEffect(reader?.current?.format, settings.scrollsPages) { selecting.clear() }
    BackHandler(open?.isAway == true) { open?.goBack() }
    BackHandler(selecting.isActive) { selecting.clear() }
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val context = LocalContext.current
    // Sheets have their own window and get the keys first.
    SideEffect { keys.isListening = open?.here != null && !isSearching && picture == null }
    DisposableEffect(keys) { onDispose { keys.isListening = false } }
    SideEffect {
        auto.isCovered = chrome || isSearching || picture != null || defining != null || whoIs != null || reader?.note != null || sheet != null || selecting.isActive
        if (open?.isPaged != false) auto.stop()
    }
    // The page must stay while something on it is being selected.
    LaunchedEffect(selecting.isActive) { if (selecting.isActive) aloud.pause() }
    // Asleep, nothing should go on moving.
    LaunchedEffect(bedtime.isAsleep) { if (bedtime.isAsleep) auto.stop() }
    var isDimming by remember { mutableStateOf(false) }
    Box(Modifier.fillMaxSize().background(palette.paper).brightnessEdge(settings, context, isWide = open?.isPaged == true) { isDimming = it }) {
        val page = reader?.current
        val here = open?.here
        if (fixed != null && !fixed.failed) {
            PagesView(fixed, surface, settings, margins, chrome, onChrome)
        } else if (reader != null && page?.format?.continuous == true) {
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
                onTap = { position -> reader.current?.let { touch(Shown(it, Offset(left, top)), position, reader, surface, chrome) } == true },
                onMiddleTap = { onChrome(!chrome) },
                gestures = Modifier
                    .pinching { point ->
                        val image = reader.current?.pictureAt(point.x - left, point.y - top)
                        image?.let { picture = it } != null
                    }
                    .selecting(selecting, haptics) { onChrome(false) },
                turns = keys.turns,
                left = if (settings.tapsForward) 1 else -1,
            ) { PageView(it, reader, surface, margins, isCurrent = it === page) }
        } else if (open?.failed == true) {
            Words(
                "There is nothing to read in this book.", Type.body, Modifier.align(Alignment.Center), palette.muted,
            )
        }

        if (open != null && here != null) {
            val height = LocalWindowInfo.current.containerSize.height.toFloat()
            SelectionLayer(
                selecting, height, with(density) { (margins.calculateTopPadding() - 8.dp).toPx() }, marks,
                define = {
                    if (Lookup.suits(open.info.language)) lookup.find(open.text(it.chapter, it.start, it.end)) else emptyList()
                },
                onDefine = { defining = it },
                whoIs = { chosen ->
                    val name = open.text(chosen.chapter, chosen.start, chosen.end).trim()
                    if (finder == null || !looksLikeName(name)) null else Named(name, finder.mentions(name, Place(chosen.chapter, chosen.start)), chosen)
                },
                onWhoIs = {
                    whoIs = it
                    selecting.clear()
                },
                reader = open,
                onNote = { noting = it },
                onCopy = {
                    clipboard.setPrimaryClip(ClipData.newPlainText("", open.text(it.chapter, it.start, it.end)))
                    selecting.clear()
                },
                onShare = {
                    quoting = Quote(open.text(it.chapter, it.start, it.end).trim(), open.info.title, open.info.authors.joinToString(", "))
                    selecting.clear()
                },
                onSearch = {
                    finder?.look(open.text(it.chapter, it.start, it.end).lineSequence().first().take(100))
                    selecting.clear()
                    isSearching = true
                },
            )
        }
        BrightnessLevel(isDimming, settings.brightness ?: 0f, settings.shade, Modifier.align(Alignment.CenterStart).padding(start = 48.dp))
        if (!chrome && !selecting.isActive) {
            val place = Modifier.align(Alignment.BottomCenter).padding(bottom = margins.calculateBottomPadding() - PAGE_BOTTOM + 8.dp)
            val origin = open?.origin
            Column(place, Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
                if (open?.isAway == true && origin != null) {
                    ReturnBar("Back to ${open.label(origin)}", Modifier, open::goBack)
                } else if (finder != null) {
                    FoundBar(finder, Modifier) { isSearching = true }
                }
                if (aloud.narrator.isActive) AloudBar(aloud, bedtime, settings.speed)
                if (auto.isOn) ScrollBar(auto, settings)
            }
        }

        AnimatedVisibility(
            chrome || open?.failed == true, Modifier.align(Alignment.TopCenter),
            enter = fadeIn(tween(160)) + slideInVertically(tween(220)) { -it / 4 },
            exit = fadeOut(tween(120)) + slideOutVertically(tween(180)) { -it / 4 },
        ) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .background(palette.surface)
                    .padding(top = margins.calculateTopPadding() - PAGE_TOP, start = 8.dp, end = 8.dp)
                    .heightIn(min = 60.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton("Back to library", onClick = onBack, draw = BackIcon)
                Words(
                    shownTitle(open?.info?.title.orEmpty()), Type.label, Modifier.weight(1f).padding(horizontal = 8.dp),
                    maxLines = 1, align = TextAlign.Center,
                )
                if (here != null) {
                    if (open.hasText) IconButton("Search this book", onClick = { isSearching = true }, draw = SearchIcon)
                    IconButton("Contents, highlights and bookmarks", onClick = { sheet = Sheet.Contents }, draw = ContentsIcon)
                }
                if (fixed != null) IconButton("Pages and theme", onClick = { sheet = Sheet.Appearance }, draw = LookIcon) else Box(
                    Modifier
                        .size(48.dp)
                        .clip(CircleShape)
                        .clickable(role = Role.Button) { sheet = Sheet.Appearance }
                        .semantics { contentDescription = "Text and theme" },
                    Alignment.Center,
                ) { Words("Aa", Type.title, Modifier.clearAndSetSemantics {}) }
            }
        }
        if (open != null && here != null) {
            AnimatedVisibility(
                chrome, Modifier.align(Alignment.BottomCenter),
                enter = fadeIn(tween(160)) + slideInVertically(tween(220)) { it / 4 },
                exit = fadeOut(tween(120)) + slideOutVertically(tween(180)) { it / 4 },
            ) {
                Scrubber(
                    open, here, marks, aloud, auto, { onChrome(false) },
                    Modifier.padding(bottom = margins.calculateBottomPadding() - PAGE_BOTTOM),
                )
            }
        }
    }
    AnimatedContent(picture, transitionSpec = { fadeIn(tween(160)) togetherWith fadeOut(tween(140)) }, label = "picture") { image ->
        if (image != null && reader != null) PictureView(image, reader) { picture = null }
    }
    reader?.note?.let { FootnoteSheet(it, reader, marks, margins) }
    defining?.let { DefinitionSheet(it, lookup) { defining = null } }
    quoting?.let { QuoteSheet(it) { quoting = null } }
    if (open != null) whoIs?.let { named ->
        MentionsSheet(named, open, onGo = { place ->
            whoIs = null
            onChrome(false)
            open.goTo(place)
        }) { whoIs = null }
    }
    if (open != null && finder != null) {
        AnimatedVisibility(isSearching, enter = fadeIn(tween(160)), exit = fadeOut(tween(120))) {
            BookSearch(finder, open, results, onClose = { isSearching = false }) {
                isSearching = false
                onChrome(false)
            }
        }
    }
    choosing?.let { (chapter, passages) ->
        ChooseTextSheet(chapter, passages, marks, onClose = { choosing = null }) {
            choosing = null
            selecting.selection = it
        }
    }
    noting?.let { selection ->
        val old = marks?.all?.firstOrNull { it.id == selection.editing }
        NoteSheet(old?.quote ?: open?.text(selection.chapter, selection.start, selection.end).orEmpty(), old?.note.orEmpty()) { note ->
            if (note.isNotBlank() || old != null) marks?.highlight(selection, note = note)
            noting = null
            selecting.clear()
        }
    }
    when (sheet) {
        Sheet.Contents -> open?.let {
            ContentsSheet(it, marks, onExport, onClose = { sheet = null }, onChosen = { sheet = null; onChrome(false) })
        }
        Sheet.Appearance -> if (fixed != null) PagesSheet(fixed, settings, bedtime) { sheet = null } else AppearanceSheet(settings, bedtime) { sheet = null }
        null -> {}
    }
}

/** How far a key scrolls: a few lines stay to find the place again. */
const val SCREENFUL = 0.86f

/** Frames at the edge before a held selection turns the page. */
private const val HOLD = 30

/** Returns true if the tap meant something on the page, rather than the page itself. */
fun touch(shown: Shown, position: Offset, reader: OpenBook, surface: Surface, chrome: Boolean): Boolean {
    val page = shown.page
    val point = shown.inside(position)
    if (surface.selecting.selection != null) {
        surface.selecting.clear()
        return true
    }
    if (chrome) return false
    page.linkAt(point.x, point.y)?.let {
        reader.follow(it)
        return true
    }
    if (page is Page) {
        val picture = page.pictureAt(point.x, point.y)
        // The sides turn pages, and a picture that fills the page leaves the
        // middle for the toolbars. Two fingers open it anywhere.
        val isMiddle = point.x > page.format.width * 0.25f && point.x < page.format.width * 0.75f
        if (picture != null && (isMiddle || page.format.continuous) && picture.height < page.format.height * 0.7f) {
            surface.onPicture(picture)
            return true
        }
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
                CustomAccessibilityAction("Select text") { surface.onChooseText(page.chapter, page.passages); true },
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
            // Counted only when the whole chapter is laid out, so the number never jumps.
            val left = reader.pagesLeft(page)?.takeIf { it > 0 }?.let { if (it == 1) "1 page left · " else "$it pages left · " }.orEmpty()
            Words(left + percent(reader.progress(page)), Type.small, color = colors.muted)
        }
    }
}

@Composable
fun PageContent(page: Page, reader: Reader, surface: Surface, modifier: Modifier) {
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
fun marksOn(page: com.ryuk.recto.layout.Sheet, surface: Surface): List<Mark> {
    val colors = palette
    val highlights = surface.marks?.on(page).orEmpty().filter { !it.isBookmark }
    val hits = surface.finder?.on(page).orEmpty()
    val current = surface.finder?.let { it.hits.getOrNull(it.current) }
    // Pages without any of the selection have nothing to do while it changes.
    val selection by remember(page, surface.selecting) {
        derivedStateOf { surface.selecting.selection?.takeIf { it.chapter == page.chapter && it.start < page.end && it.end > page.start } }
    }
    val spoken by remember(page, surface.narrator) {
        derivedStateOf { surface.narrator?.spoken?.takeIf { it.chapter == page.chapter && it.start < page.end && it.end > page.start } }
    }
    return remember(page, colors, highlights, hits, current, selection, spoken) {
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
            spoken?.let { add(Mark(page.areas(it.start, it.end), colors.accent.copy(alpha = 0.18f).toArgb())) }
            selection?.let { add(Mark(page.areas(it.start, it.end), colors.accent.copy(alpha = 0.28f).toArgb())) }
        }
    }
}

/** Small, as the page is what matters, and always there while a voice is reading. */
@Composable
private fun AloudBar(aloud: ReadAloud, bedtime: Bedtime, speed: Float) {
    val isPlaying = aloud.narrator.isPlaying
    Row(
        Modifier.clip(CircleShape).background(palette.surface).border(1.dp, palette.line, CircleShape).padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(if (isPlaying) "Pause" else "Go on", onClick = aloud::toggle, draw = if (isPlaying) PauseIcon else PlayIcon)
        Box(
            Modifier.heightIn(min = 48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = "Change the speed", onClick = aloud::nextSpeed)
                .padding(horizontal = 14.dp),
            Alignment.Center,
        ) { Words("${if (speed % 1f == 0f) speed.toInt().toString() else speed.toString()}×", Type.label) }
        val minutes = minutesLeft(bedtime)
        Box(
            Modifier.heightIn(min = 48.dp).clip(CircleShape)
                .clickable(role = Role.Button, onClickLabel = "Stop after a while", onClick = bedtime::nextTimer)
                .padding(horizontal = 10.dp),
            Alignment.Center,
        ) {
            val left = minutes
            val ink = palette.ink
            if (left == null) Canvas(Modifier.size(22.dp).semantics { contentDescription = "Sleep timer off" }) { MoonIcon(ink) } else {
                Words("$left min", Type.label, color = palette.accent)
            }
        }
        IconButton("Stop reading aloud", onClick = aloud::stop, draw = CloseIcon)
    }
}

/** Whole minutes until the sleep timer runs out, counting the one under way; null when it is off. */
@Composable
private fun minutesLeft(bedtime: Bedtime): Long? {
    val sleepAt = bedtime.sleepAt
    val minutes by produceState<Long?>(null, sleepAt) {
        while (sleepAt != null) {
            value = ((sleepAt - SystemClock.elapsedRealtime()) / 60_000 + 1).coerceAtLeast(1)
            delay(5_000)
        }
        value = null
    }
    return minutes
}

/** Warm light and the sleep timer, for reading in bed. */
@Composable
private fun Night(settings: Settings, bedtime: Bedtime) {
    Stepper("Warm light", WARMTH_NAMES[warmthStep(settings.warmth)], WARMTH_NAMES.indices, warmthStep(settings.warmth)) {
        settings.chooseWarmth(it / WARMTH_NAMES.lastIndex.toFloat())
    }
    Column {
        val left = minutesLeft(bedtime)
        Words(if (left == null) "Sleep timer" else "Sleep timer, $left min left", Type.body, Modifier.padding(bottom = 6.dp))
        Row(Modifier.fillMaxWidth().sideways(), Arrangement.spacedBy(8.dp)) {
            Chip("Off", bedtime.length == 0L) { bedtime.choose(null) }
            for (length in Bedtime.TIMERS) {
                val minutes = length / 60_000
                Chip(if (minutes < 60) "$minutes min" else "${minutes / 60} hour", bedtime.length == length) { bedtime.choose(length) }
            }
        }
        Words("The screen and the voice fade out together.", Type.small, Modifier.padding(top = 6.dp), palette.muted)
    }
}

private fun warmthStep(warmth: Float) = (warmth * WARMTH_NAMES.lastIndex).roundToInt().coerceIn(WARMTH_NAMES.indices)

private val WARMTH_NAMES = listOf("Off", "Low", "Medium", "High", "Highest")

@Composable
private fun ScrollBar(auto: AutoScroll, settings: Settings) {
    val step = settings.scrollSpeed
    Row(
        Modifier.clip(CircleShape).background(palette.surface).border(1.dp, palette.line, CircleShape).padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(if (auto.isPaused) "Go on" else "Pause", onClick = auto::toggle, draw = if (auto.isPaused) PlayIcon else PauseIcon)
        val isSlowest = step == AutoScroll.SPEEDS.first
        val isFastest = step == AutoScroll.SPEEDS.last
        IconButton("Slower", color = if (isSlowest) palette.line else palette.ink, onClick = { if (!isSlowest) settings.chooseScrollSpeed(step - 1) }, draw = MinusIcon)
        Words("$step", Type.label, Modifier.width(28.dp).semantics { contentDescription = "Speed $step" }, align = TextAlign.Center)
        IconButton("Faster", color = if (isFastest) palette.line else palette.ink, onClick = { if (!isFastest) settings.chooseScrollSpeed(step + 1) }, draw = PlusIcon)
        IconButton("Stop scrolling", onClick = auto::stop, draw = CloseIcon)
    }
}

/** Leads back after a link, until reading goes on. */
@Composable
private fun ReturnBar(text: String, modifier: Modifier, onBack: () -> Unit) {
    Row(
        modifier
            .clip(CircleShape)
            .background(palette.surface)
            .border(1.dp, palette.line, CircleShape)
            .clickable(role = Role.Button, onClick = onBack)
            .heightIn(min = 48.dp)
            .padding(start = 16.dp, end = 20.dp),
        Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
    ) {
        val ink = palette.ink
        Canvas(Modifier.size(18.dp)) { BackIcon(ink) }
        Words(text, Type.label)
    }
}

/** Hangs over the top edge of a bookmarked page. */
@Composable
fun Ribbon(modifier: Modifier, height: Dp) {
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
        Scrolling(surface.auto, state)
        LaunchedEffect(state, surface.turns) {
            // Each in its own coroutine, as a touch cancels it.
            surface.turns.collect { launch { state.animateScrollBy(it * state.layoutInfo.viewportSize.height * SCREENFUL) } }
        }
        LaunchedEffect(state, surface.narrator) {
            val narrator = surface.narrator ?: return@LaunchedEffect
            /** Distance from the top of the screen, or null if it is not near. */
            fun heightOf(sentence: Sentence): Int? = state.layoutInfo.let { info ->
                info.visibleItemsInfo.firstNotNullOfOrNull { item ->
                    latest.firstOrNull { it.key == item.key && it.chapter == sentence.chapter && sentence.start in it.start until it.end }
                        ?.let { item.offset - info.viewportStartOffset + it.yOf(sentence.start) }
                }
            }
            var last: Sentence? = null
            snapshotFlow { narrator.spoken }.filterNotNull().collectLatest { sentence ->
                val room = state.layoutInfo.viewportSize.height
                // Whoever scrolled away to look at something else is left alone.
                val wasSeen = last?.let { before -> heightOf(before)?.let { it > -room / 3 && it < room } == true } != false
                last = sentence
                val y = heightOf(sentence)
                if (!wasSeen || y != null && y > 0 && y < room * 0.7f) return@collectLatest
                if (y != null) return@collectLatest state.animateScrollBy(y - room * 0.14f).let {}
                val index = latest.indexOfFirst { it.chapter == sentence.chapter && sentence.start in it.start until it.end }
                if (index >= 0) state.scrollToItem(index, (latest[index].yOf(sentence.start) - room * 0.14f).toInt())
            }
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
                        if (shown == null || !touch(shown, position, reader, latestSurface, isChrome)) onChrome(!isChrome)
                    }
                }
                .pinching { point ->
                    val shown = viewport.visible().lastOrNull { it.origin.y <= point.y }
                    val image = shown?.let { (it.page as Page).pictureAt(point.x - it.origin.x, point.y - it.origin.y) }
                    image?.let(latestSurface.onPicture) != null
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
private fun Scrubber(reader: OpenBook, page: Stretch, marks: Marks?, aloud: ReadAloud, auto: AutoScroll, onStart: () -> Unit, modifier: Modifier) {
    val progress = reader.progress()
    val title = reader.title()
    val onSeek = reader::seek
    var dragged by remember { mutableFloatStateOf(-1f) }
    val shown = if (dragged >= 0) dragged else progress
    val colors = palette
    Column(Modifier.fillMaxWidth().background(colors.surface).then(modifier).padding(horizontal = 28.dp, vertical = 12.dp)) {
        Row(Modifier.padding(top = 4.dp)) {
            Words(title, Type.small, Modifier.weight(1f).padding(end = 16.dp), colors.muted, maxLines = 1)
            Words(reader.label(shown), Type.small, color = colors.muted)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (reader.hasText) {
                val isPlaying = aloud.narrator.isPlaying
                IconButton(
                    if (isPlaying) "Stop reading aloud" else "Read aloud", Modifier.padding(end = 12.dp).offset(x = (-12).dp),
                    color = if (isPlaying) colors.accent else colors.ink,
                    onClick = {
                        auto.stop()
                        if (isPlaying) aloud.stop() else aloud.start(reader)
                        onStart()
                    },
                    draw = AloudIcon,
                )
            }
            if (!reader.isPaged) IconButton(
                if (auto.isOn) "Stop scrolling by itself" else "Scroll by itself",
                if (reader.hasText) Modifier.padding(end = 4.dp).offset(x = (-20).dp) else Modifier.padding(end = 12.dp).offset(x = (-12).dp),
                color = if (auto.isOn) colors.accent else colors.ink,
                onClick = {
                    aloud.stop()
                    if (auto.isOn) auto.stop() else auto.start()
                    onStart()
                },
                draw = ScrollIcon,
            )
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
            TextButton("Back to where you were, ${reader.label(origin)}", Modifier.align(Alignment.CenterHorizontally), reader::goBack)
        }
    }
}

@Composable
private fun AppearanceSheet(settings: Settings, bedtime: Bedtime, onClose: () -> Unit) {
    val style = settings.style
    var more by rememberSaveable { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val resolver = LocalContext.current.contentResolver
    // Bold and italic are often files of their own, so several can be picked at once.
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { files ->
        if (files.isNotEmpty()) scope.launch { settings.fonts.add(resolver, files)?.let { settings.choose(settings.style.copy(font = it)) } }
    }
    // No shade over the page, so changes can be judged live.
    BottomSheet(onClose, scrim = Color.Transparent) {
        Stepper("Text size", "${style.textSize}", ReadingStyle.TEXT_SIZES, style.textSize) {
            settings.choose(style.copy(textSize = it))
        }
        Row(Modifier.fillMaxWidth().sideways(), Arrangement.spacedBy(10.dp)) {
            for (font in BundledFont.entries + settings.fonts.all) {
                val assets = LocalContext.current.assets
                val family = remember(font) { FontFamily(font.load(assets)) }
                // Narrow enough that the next one looks out from the edge.
                Choice(font.label, style.font == font, SolidColor(palette.paper), Modifier.width(72.dp), { settings.choose(style.copy(font = font)) }) {
                    Words("Aa", Type.title.copy(fontFamily = family), Modifier.clearAndSetSemantics {})
                }
            }
            val ink = palette.ink
            Choice("Add", false, SolidColor(palette.paper), Modifier.width(72.dp), { picker.launch(FONT_FILES) }) { Canvas(Modifier.size(16.dp)) { PlusIcon(ink) } }
        }
        settings.fonts.problem?.let { Words(it, Type.small, color = palette.muted) }
        Themes(settings)
        Night(settings, bedtime)
        AnimatedVisibility(more) {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Stepper("Line spacing", SPACING_NAMES[style.spacing], ReadingStyle.SPACINGS, style.spacing) {
                    settings.choose(style.copy(spacing = it))
                }
                Stepper("Margins", MARGIN_NAMES[style.margins], ReadingStyle.MARGINS, style.margins) {
                    settings.choose(style.copy(margins = it))
                }
                Toggle("Scroll instead of turning pages", style.scroll) { settings.choose(style.copy(scroll = it)) }
                Toggle("Keep the book's own layout", style.bookStyle) { settings.choose(style.copy(bookStyle = it)) }
                Toggle("Justify text", style.justify) { settings.choose(style.copy(justify = it)) }
                Toggle("Use this look for this book only", settings.hasOwnStyle, settings::separate)
                (style.font as? OwnFont)?.let { font -> ActionRow("Remove the font ${font.label}") { settings.remove(font) } }
            }
        }
        TextButton(if (more) "Less" else "More", Modifier.align(Alignment.CenterHorizontally)) { more = !more }
    }
}

private val SPACING_NAMES = listOf("Tightest", "Tight", "Normal", "Loose", "Loosest")
private val MARGIN_NAMES = listOf("Narrow", "Normal", "Wide", "Widest")

/** File managers disagree about what kind of file a font is. */
private val FONT_FILES = arrayOf(
    "font/*", "application/x-font-ttf", "application/x-font-otf", "application/font-sfnt", "application/vnd.ms-opentype", "application/octet-stream",
)

@Composable
private fun Themes(settings: Settings) = Row(Modifier.fillMaxWidth().sideways(), Arrangement.spacedBy(10.dp)) {
    for (choice in ThemeChoice.entries) {
        val colors = paletteFor(choice)
        // Auto is both: light by day, dark by night.
        val background = if (choice == ThemeChoice.Auto) {
            Brush.linearGradient(0.5f to Paper.paper, 0.5f to Dusk.paper)
        } else {
            SolidColor(colors.paper)
        }
        // Narrow enough that the next one looks out from the edge.
        Choice(choice.name, settings.theme == choice, background, Modifier.width(64.dp), { settings.choose(choice) }) {
            if (choice == ThemeChoice.Auto) {
                Row(Modifier.clearAndSetSemantics {}) {
                    Words("A", Type.title, color = Paper.ink)
                    Words("a", Type.title, color = Dusk.ink)
                }
            } else {
                Words("Aa", Type.title, Modifier.clearAndSetSemantics {}, colors.ink)
            }
        }
    }
}

/** The few choices that make sense for fixed pages. */
@Composable
private fun PagesSheet(reader: PageReader, settings: Settings, bedtime: Bedtime, onClose: () -> Unit) {
    BottomSheet(onClose, scrim = Color.Transparent) {
        Themes(settings)
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (!reader.isStrip) Toggle("Scroll instead of turning pages", settings.scrollsPages) { settings.choosePages(scroll = it) }
            if (reader.isStrip) {
                // Scrolling down has no direction to choose.
            } else if (reader.isComic) {
                Toggle("Turn pages from right to left", reader.isRightToLeft, reader::choose)
            } else {
                Toggle("Color pages like the theme", settings.tintsPages) { settings.choosePages(tint = it) }
                if (!settings.scrollsPages) Toggle("Cut off white edges", settings.cropsPages) { settings.choosePages(crop = it) }
            }
            Night(settings, bedtime)
        }
    }
}

/** One of a row of samples, with its name below. */
@Composable
private fun Choice(
    label: String,
    chosen: Boolean,
    background: Brush,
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
