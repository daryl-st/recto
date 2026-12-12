package io.github.daryl_st.recto.ui

import android.graphics.Bitmap
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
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
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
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
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import io.github.daryl_st.recto.data.ReadingStyle
import io.github.daryl_st.recto.data.Settings
import io.github.daryl_st.recto.data.ThemeChoice
import io.github.daryl_st.recto.layout.LinkSpan
import io.github.daryl_st.recto.layout.Page
import io.github.daryl_st.recto.layout.ReadingFont
import io.github.daryl_st.recto.layout.TextItem
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.filter

private enum class Sheet { Contents, Appearance }

/** [margins] surround the text; the same values produced the page layout. */
@Composable
fun ReaderScreen(
    reader: Reader?,
    settings: Settings,
    margins: PaddingValues,
    chrome: Boolean,
    onChrome: (Boolean) -> Unit,
    onBack: () -> Unit,
) {
    var sheet by remember { mutableStateOf<Sheet?>(null) }
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    Box(Modifier.fillMaxSize().background(palette.paper)) {
        val page = reader?.current
        if (reader != null && page?.format?.continuous == true) {
            ScrollView(reader, margins, chrome, onChrome)
        } else if (reader != null && page != null) {
            val left = with(density) { margins.calculateStartPadding(direction).toPx() }
            val top = with(density) { margins.calculateTopPadding().toPx() }
            PageTurner(
                reader.previous, page, reader.next,
                onTurn = { onChrome(false); reader.turn(it) },
                onTap = { position ->
                    val link = if (chrome) null else linkAt(reader.current, position - Offset(left, top))
                    if (link != null) reader.follow(link)
                    link != null
                },
                onMiddleTap = { onChrome(!chrome) },
            ) { PageView(it, reader, margins, isCurrent = it === page) }
        } else if (reader?.failed == true) {
            Words(
                "There is nothing to read in this book.", Type.body, Modifier.align(Alignment.Center), palette.muted,
            )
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
                if (reader?.info?.toc?.isNotEmpty() == true) {
                    IconButton("Contents", onClick = { sheet = Sheet.Contents }, draw = ContentsIcon)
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
                    reader.progress(), reader.title(page), reader::seek,
                    Modifier.padding(bottom = margins.calculateBottomPadding() - PAGE_BOTTOM),
                )
            }
        }
    }
    when (sheet) {
        Sheet.Contents -> reader?.let { ContentsSheet(it, onClose = { sheet = null }, onChosen = { sheet = null; onChrome(false) }) }
        Sheet.Appearance -> AppearanceSheet(settings) { sheet = null }
        null -> {}
    }
}

/** Space between the safe area and the text, above and below. */
val PAGE_TOP = 24.dp
val PAGE_BOTTOM = 48.dp

@Composable
private fun PageView(page: Page, reader: Reader, margins: PaddingValues, isCurrent: Boolean) {
    val colors = palette
    val semantics = if (isCurrent) {
        Modifier.semantics {
            contentDescription = page.text
            customActions = listOf(
                CustomAccessibilityAction("Next page") { reader.turn(1) },
                CustomAccessibilityAction("Previous page") { reader.turn(-1) },
            )
        }
    } else {
        Modifier.clearAndSetSemantics {}
    }
    Box(Modifier.fillMaxSize().background(colors.paper).then(semantics)) {
        PageContent(page, reader, Modifier.fillMaxSize().padding(margins))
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
private fun PageContent(page: Page, reader: Reader, modifier: Modifier) {
    val colors = palette
    var bitmaps by remember(page) { mutableStateOf(emptyMap<String, Bitmap>()) }
    LaunchedEffect(page) {
        for (image in page.images) {
            reader.bitmap(image.path, image.width)?.let { bitmaps = bitmaps + (image.path to it) }
        }
    }
    Box(
        modifier.drawBehind {
            val images = bitmaps
            drawIntoCanvas {
                page.draw(it.nativeCanvas, colors.ink.toArgb(), colors.muted.toArgb(), colors.accent.toArgb(), images)
            }
            reader.onDrawn()
        },
    )
}

/** One long column of tiles. New chapters join at either end while reading. */
@Composable
private fun ScrollView(reader: Reader, margins: PaddingValues, chrome: Boolean, onChrome: (Boolean) -> Unit) {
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
        LazyColumn(Modifier.fillMaxSize(), state, contentPadding = PaddingValues(vertical = margins.calculateTopPadding())) {
            items(tiles, key = { it.key }) { tile ->
                Box(
                    Modifier
                        .fillMaxWidth()
                        .height(with(density) { tile.height.toDp() })
                        .graphicsLayer()
                        .pointerInput(tile) {
                            detectTapGestures { position ->
                                val link = if (isChrome) null else linkAt(tile, position - Offset(left.toPx(), 0f))
                                if (link != null) reader.follow(link) else onChrome(!isChrome)
                            }
                        }
                        .semantics { contentDescription = tile.text },
                ) { PageContent(tile, reader, Modifier.fillMaxSize().padding(horizontal = left)) }
            }
        }
    }
}

/** Unique within one layout. */
private val Page.key get() = "$chapter:$start"

private fun linkAt(page: Page?, point: Offset): String? {
    for (item in page?.items.orEmpty()) {
        if (item !is TextItem || point.y < item.y || point.y >= item.y + item.height) continue
        val spanned = item.layout.text as? android.text.Spanned ?: return null
        val line = item.layout.getLineForVertical((point.y - item.y).toInt() + item.layout.getLineTop(item.firstLine))
        // Footnote marks are tiny, so accept touches a little to either side.
        for (nudge in intArrayOf(0, -12, 12, -24, 24)) {
            val x = point.x - item.x + nudge
            if (x < item.layout.getLineLeft(line) || x > item.layout.getLineRight(line)) continue
            val offset = item.layout.getOffsetForHorizontal(line, x)
            spanned.getSpans(offset, offset, LinkSpan::class.java).firstOrNull()?.let { return it.target }
        }
        return null
    }
    return null
}

@Composable
private fun Scrubber(progress: Float, title: String, onSeek: (Float) -> Unit, modifier: Modifier) {
    var dragged by remember { mutableFloatStateOf(-1f) }
    val shown = if (dragged >= 0) dragged else progress
    val colors = palette
    Column(Modifier.fillMaxWidth().background(colors.surface).then(modifier).padding(horizontal = 28.dp, vertical = 12.dp)) {
        Row(Modifier.padding(top = 4.dp)) {
            Words(title, Type.small, Modifier.weight(1f).padding(end = 16.dp), colors.muted, maxLines = 1)
            Words(percent(shown), Type.small, color = colors.muted)
        }
        Canvas(
            Modifier
                .fillMaxWidth()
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
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ContentsSheet(reader: Reader, onClose: () -> Unit, onChosen: () -> Unit) {
    val toc = reader.info.toc
    val here = reader.current?.let(reader::title)
    val active = toc.indexOfFirst { it.title == here }
    ModalBottomSheet(onDismissRequest = onClose, containerColor = palette.surface, contentColor = palette.ink) {
        LazyColumn(
            state = rememberLazyListState(initialFirstVisibleItemIndex = (active - 3).coerceAtLeast(0)),
            contentPadding = PaddingValues(bottom = 24.dp),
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
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AppearanceSheet(settings: Settings, onClose: () -> Unit) {
    val style = settings.style
    var more by rememberSaveable { mutableStateOf(false) }
    ModalBottomSheet(
        onDismissRequest = onClose, containerColor = palette.surface, contentColor = palette.ink,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        // Keep the page visible and unshaded, so changes can be judged live.
        scrimColor = Color.Transparent,
    ) {
        // The sheet has its own window, which must follow theme changes too.
        val window = (LocalView.current.parent as? DialogWindowProvider)?.window
        val light = !palette.isDark
        LaunchedEffect(window, light) {
            val bars = WindowCompat.getInsetsController(window ?: return@LaunchedEffect, window.decorView)
            bars.isAppearanceLightStatusBars = light
            bars.isAppearanceLightNavigationBars = light
        }
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(start = 28.dp, end = 28.dp, bottom = 20.dp),
            Arrangement.spacedBy(20.dp),
        ) {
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
            Box(
                Modifier
                    .align(Alignment.CenterHorizontally)
                    .clip(CircleShape)
                    .clickable(role = Role.Button) { more = !more }
                    .padding(horizontal = 24.dp, vertical = 14.dp),
            ) { Words(if (more) "Less" else "More", Type.label, color = palette.accent) }
        }
    }
}

@Composable
private fun Stepper(label: String, value: String, range: IntRange, current: Int, onChange: (Int) -> Unit) {
    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
        Words(label, Type.body)
        Row(verticalAlignment = Alignment.CenterVertically) {
            StepButton("$label, less", current > range.first, MinusIcon) { onChange(current - 1) }
            Words(value, Type.label, Modifier.width(44.dp).semantics { contentDescription = "$label $value" }, align = TextAlign.Center)
            StepButton("$label, more", current < range.last, PlusIcon) { onChange(current + 1) }
        }
    }
}

@Composable
private fun StepButton(label: String, enabled: Boolean, icon: DrawScope.(Color) -> Unit, onClick: () -> Unit) {
    val color = if (enabled) palette.ink else palette.line
    Box(
        Modifier
            .size(48.dp)
            .clip(CircleShape)
            .background(palette.paper)
            .clickable(enabled, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        Alignment.Center,
    ) { Canvas(Modifier.size(16.dp)) { icon(color) } }
}

@Composable
private fun Toggle(label: String, on: Boolean, onChange: (Boolean) -> Unit) {
    val knob by animateFloatAsState(if (on) 1f else 0f, tween(160), label = "toggle")
    val colors = palette
    Row(
        Modifier.fillMaxWidth().height(48.dp).toggleable(on, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Words(label, Type.body, Modifier.weight(1f).padding(end = 16.dp))
        Canvas(Modifier.size(width = 46.dp, height = 28.dp)) {
            val radius = size.height / 2
            drawRoundRect(lerp(colors.line, colors.accent, knob), cornerRadius = CornerRadius(radius))
            drawCircle(colors.paper, radius - 4.dp.toPx(), Offset(radius + (size.width - 2 * radius) * knob, radius))
        }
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
