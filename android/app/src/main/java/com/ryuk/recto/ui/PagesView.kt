package com.ryuk.recto.ui

import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.runtime.SideEffect
import android.graphics.Bitmap
import android.graphics.BlendMode as AndroidBlendMode
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import com.ryuk.recto.data.Settings
import com.ryuk.recto.layout.Mark
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/** Fixed pages, turning or scrolling, with pinching to enlarge them. */
@Composable
fun PagesView(reader: PageReader, surface: Surface, settings: Settings, margins: PaddingValues, chrome: Boolean, onChrome: (Boolean) -> Unit) {
    val size = LocalWindowInfo.current.containerSize
    if (size.width <= 0 || size.height <= 0) return
    SideEffect {
        reader.isPaged = !settings.scrollsPages && !reader.isStrip
        reader.isCropping = settings.cropsPages && reader.isPaged
    }
    val colors = palette
    val tint = if (reader.isComic || !settings.tintsPages) null else remember(colors) { tintOf(colors) }
    // A new size lays everything out again.
    key(size) {
        if (settings.scrollsPages || reader.isStrip) ScrollingPages(reader, surface, size, tint, margins, chrome, onChrome)
        // Turned sideways, a comic shows two pages, as a printed one does.
        else if (reader.isComic && size.width > size.height) TurningSpreads(reader, surface, settings.tapsForward, size, tint, margins, chrome, onChrome)
        else TurningPages(reader, surface, settings.tapsForward, size, tint, margins, chrome, onChrome)
    }
}

/** Maps white to paper and black to ink, and everything in between. */
private fun tintOf(colors: Palette): ColorMatrixColorFilter {
    val (ink, paper) = colors.ink to colors.paper
    // Brightness only, so that colored pictures do not turn into their negatives' colors on dark paper.
    fun row(ink: Float, paper: Float, own: Int): FloatArray {
        val range = paper - ink
        val shares = floatArrayOf(0.213f, 0.715f, 0.072f)
        val row = FloatArray(5)
        for (i in 0..2) row[i] = if (colors.isDark) range * shares[i] else if (i == own) range else 0f
        row[4] = ink * 255
        return row
    }
    return ColorMatrixColorFilter(
        ColorMatrix(
            row(ink.red, paper.red, 0) + row(ink.green, paper.green, 1) + row(ink.blue, paper.blue, 2) + floatArrayOf(0f, 0f, 0f, 1f, 0f),
        ),
    )
}

/** How much the view is enlarged, and where its content starts on the screen. */
class Zoom(private val view: IntSize, private val limit: Float) {
    var scale by mutableFloatStateOf(1f)
        private set
    var origin by mutableStateOf(Offset.Zero)
        private set

    /** Fingers are on it, or it is still moving. */
    var isMoving by mutableStateOf(false)

    /** Size of the content at its normal size. */
    var content = IntSize(view.width, view.height)
        set(value) {
            if (field == value) return
            field = value
            origin = clamp(origin, scale)
        }
    val isZoomed get() = scale > 1.01f
    private var motion: Job? = null

    init {
        origin = clamp(Offset.Zero, 1f)
    }

    /** Content smaller than the view stays in the middle; larger content covers it. */
    private fun clamp(origin: Offset, scale: Float): Offset {
        fun along(at: Float, length: Float, room: Int) = if (length <= room) (room - length) / 2 else at.coerceIn(room - length, 0f)
        return Offset(along(origin.x, content.width * scale, view.width), along(origin.y, content.height * scale, view.height))
    }

    fun change(center: Offset, pan: Offset, factor: Float) {
        val next = (scale * factor).coerceIn(0.8f, limit)
        origin = clamp(center + pan - (center - origin) * (next / scale), next)
        scale = next
    }

    /** Whether the content can still move in this direction. */
    fun hasMore(x: Float) = if (x < 0) origin.x + content.width * scale > view.width + 1 else origin.x < -1

    fun stop() = motion?.cancel()

    /** Enlarges around a point, or shows everything again. */
    fun toggle(scope: CoroutineScope, point: Offset) = animateTo(scope, if (isZoomed) 1f else 2.4f, point)

    fun settle(scope: CoroutineScope) {
        if (scale < 1.08f) animateTo(scope, 1f, Offset(view.width / 2f, view.height / 2f)) else isMoving = false
    }

    private fun animateTo(scope: CoroutineScope, goal: Float, point: Offset) {
        motion?.cancel()
        isMoving = true
        motion = scope.launch {
            try {
                animate(scale, goal, animationSpec = tween(220)) { value, _ -> change(point, Offset.Zero, value / scale) }
            } finally {
                isMoving = false
            }
        }
    }

    fun reset() {
        motion?.cancel()
        isMoving = false
        scale = 1f
        origin = clamp(Offset.Zero, 1f)
    }
}

/**
 * Two fingers enlarge, and one moves what is enlarged. Runs before the pages
 * themselves see the touch. With [isFree], one finger is only followed
 * sideways and never kept from the content, which scrolls by itself.
 */
fun Modifier.zooming(zoom: Zoom, scope: CoroutineScope, isFree: Boolean, isBusy: () -> Boolean) = pointerInput(zoom) {
    awaitEachGesture {
        awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        zoom.stop()
        var pinched = false
        var decided = false
        var pans = false
        var moved = Offset.Zero
        while (true) {
            val event = awaitPointerEvent(PointerEventPass.Initial)
            val fingers = event.changes.count { it.pressed }
            if (fingers == 0) {
                if (pinched) event.changes.forEach { it.consume() }
                break
            }
            if (isBusy()) continue
            if (fingers >= 2) {
                pinched = true
                zoom.isMoving = true
                val center = event.calculateCentroid(useCurrent = false)
                if (center != Offset.Unspecified) zoom.change(center, event.calculatePan(), event.calculateZoom())
                event.changes.forEach { it.consume() }
                continue
            }
            val change = event.changes.first { it.pressed }
            if (!zoom.isZoomed) {
                // What is left of a pinch must not turn the page.
                if (pinched) change.consume()
                continue
            }
            val step = change.positionChange()
            if (isFree) {
                zoom.change(change.position, Offset(step.x, 0f), 1f)
                if (pinched) change.consume()
                continue
            }
            moved += step
            if (!decided && (pinched || moved.getDistance() > viewConfiguration.touchSlop)) {
                decided = true
                // At the edge, going on turns the page.
                pans = pinched || abs(moved.x) < abs(moved.y) || zoom.hasMore(moved.x)
            }
            if (pans) {
                zoom.isMoving = true
                zoom.change(change.position, step, 1f)
                change.consume()
            }
        }
        if (zoom.isMoving) zoom.settle(scope)
    }
}

/** Two taps in the middle enlarge; only there does a single one wait for the second. */
class MiddleTap(private val scope: CoroutineScope, private val onSingle: () -> Unit, private val onDouble: (Offset) -> Unit) {
    private var waiting: Job? = null

    fun tap(point: Offset) {
        if (waiting?.isActive == true) {
            waiting?.cancel()
            return onDouble(point)
        }
        waiting = scope.launch {
            delay(DOUBLE_TAP)
            onSingle()
        }
    }

    private companion object {
        const val DOUBLE_TAP = 220L
    }
}

/** A sharper picture of the part of a page that is on screen. */
private class Detail(val piece: Piece, val bitmap: Bitmap)

// --- Turning ---------------------------------------------------------------

@Composable
private fun TurningPages(
    reader: PageReader, surface: Surface, tapsForward: Boolean, size: IntSize, tint: ColorMatrixColorFilter?, margins: PaddingValues, chrome: Boolean, onChrome: (Boolean) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    val current = reader.current
    val zooms = remember(reader) { HashMap<Int, Zoom>() }
    fun zoomOf(page: Int) = zooms.getOrPut(page) { Zoom(size, MAX_ZOOM) }
    val zoom = zoomOf(current).also { it.content = fit(reader, current, size) }
    LaunchedEffect(current) {
        // A page keeps its place while it slides away, and starts over next time.
        delay(600)
        zooms.forEach { (page, zoom) -> if (page != current) zoom.reset() }
        zooms.keys.retainAll(current - 1..current + 1)
    }
    fun shown(page: Int): Shown? = reader.leaf(page)?.let { leaf ->
        val whole = Whole.of(zoomOf(page), reader.crop(page))
        Shown(leaf, whole.origin, whole.width / leaf.width)
    }
    surface.selecting.viewport = remember(reader) {
        object : Viewport {
            override fun visible() = listOfNotNull(shown(reader.current))

            // Every page is a chapter of its own, and a selection stays in one.
            override suspend fun advance(direction: Int, step: Int) = false
        }
    }
    val isChrome by rememberUpdatedState(chrome)
    val show by rememberUpdatedState(onChrome)
    val middle = remember(reader) { MiddleTap(scope, { show(!isChrome) }) { point -> show(false); zoomOf(reader.current).toggle(scope, point) } }
    val forward = if (reader.isRightToLeft) -1 else 1
    var tapped by remember { mutableStateOf(Offset.Zero) }
    Box(Modifier.fillMaxSize().zooming(zoom, scope, isFree = false) { surface.selecting.isHeld }) {
        PageTurner(
            (current - forward).takeIf(reader::hasPage), current, (current + forward).takeIf(reader::hasPage),
            onTurn = {
                surface.selecting.clear()
                onChrome(false)
                reader.turn(it * forward)
            },
            onTap = { position ->
                tapped = position
                shown(reader.current)?.let { touch(it, position, reader, surface, isChrome) } == true
            },
            onMiddleTap = { middle.tap(tapped) },
            gestures = Modifier.selecting(surface.selecting, haptics) { onChrome(false) },
            turns = remember(surface.turns, forward) { surface.turns.map { it * forward } },
            left = if (tapsForward) forward else -1,
            right = if (tapsForward) forward else 1,
        ) { page -> PageSheet(reader, page, zoomOf(page), surface, size, tint, margins, isCurrent = page == current) }
    }
}

/** Where the whole page is on screen, when only [crop] of it fills the content of [zoom]. */
private class Whole(val origin: Offset, val width: Float, val height: Float) {
    companion object {
        fun of(zoom: Zoom, crop: RectF): Whole {
            val width = zoom.content.width * zoom.scale / crop.width()
            val height = zoom.content.height * zoom.scale / crop.height()
            return Whole(zoom.origin - Offset(crop.left * width, crop.top * height), width, height)
        }
    }
}

/** The shown part of a page inside the screen. */
private fun fit(reader: PageReader, page: Int, size: IntSize): IntSize {
    val crop = reader.crop(page)
    val proportion = reader.proportion(page) * crop.height() / crop.width()
    val width = min(size.width.toFloat(), size.height / proportion)
    return IntSize(width.roundToInt().coerceAtLeast(1), (width * proportion).roundToInt().coerceAtLeast(1))
}

@Composable
private fun PageSheet(
    reader: PageReader, page: Int, zoom: Zoom, surface: Surface, size: IntSize, tint: ColorMatrixColorFilter?, margins: PaddingValues, isCurrent: Boolean,
) {
    val colors = palette
    LaunchedEffect(page, reader.isCropping) {
        if (!isCurrent) delay(NEIGHBOR)
        reader.prepare(page)
    }
    val fitted = fit(reader, page, size).also { zoom.content = it }
    val isReady = reader.isReady(page)
    val piece = reader.shown(page, fitted.width)
    // Until its edges are found, the page is not shown at all, rather than whole first.
    var bitmap by remember(piece, isReady) { mutableStateOf(if (isReady) reader.ready(piece) else null) }
    var detail by remember(piece) { mutableStateOf<Detail?>(null) }
    LaunchedEffect(piece, isReady, isCurrent) {
        if (!isReady) return@LaunchedEffect
        // The page being read comes before the ones around it, and stops their drawing.
        if (bitmap == null && !isCurrent) delay(NEIGHBOR)
        if (bitmap == null) bitmap = reader.picture(piece)
        reader.readText(page)
    }
    LaunchedEffect(piece, isCurrent) {
        if (!isCurrent) return@LaunchedEffect
        snapshotFlow { Triple(zoom.isMoving, zoom.scale, zoom.origin) }.collectLatest { (isMoving, scale, origin) ->
            if (isMoving) return@collectLatest
            delay(60)
            val whole = Whole.of(zoom, reader.crop(page))
            val area = RectF(0f, 0f, size.width.toFloat(), size.height.toFloat()).apply { offset(-whole.origin.x, -whole.origin.y) }
            detail = sharper(reader, page, (whole.width / scale).roundToInt(), scale, area)
        }
    }
    Holding(reader, bitmap)
    Holding(reader, detail?.bitmap)
    val leaf = reader.leaf(page)
    val marks = if (leaf != null) marksOn(leaf, surface) else emptyList()
    val description = pageDescription(reader, page)
    val semantics = if (isCurrent) {
        Modifier.semantics {
            contentDescription = description
            customActions = listOf(
                CustomAccessibilityAction("Next page") { reader.turn(1) },
                CustomAccessibilityAction("Previous page") { reader.turn(-1) },
                CustomAccessibilityAction("Bookmark") { leaf?.let { surface.marks?.toggleBookmark(it) }; true },
                CustomAccessibilityAction("Select text") {
                    leaf?.text?.takeIf { it.isNotBlank() }?.let { surface.onChooseText(page, listOf(com.ryuk.recto.speech.Passage(0, it))) } != null
                },
            )
        }
    } else {
        Modifier.clearAndSetSemantics {}
    }
    Box(Modifier.fillMaxSize().drawBehind { drawRect(colors.paper) }.then(semantics)) {
        Box(
            Modifier.fillMaxSize().clipToBounds().drawBehind {
                val whole = Whole.of(zoom, reader.crop(page))
                drawPage(whole.origin, whole.width, whole.height, bitmap, detail, tint, reader.isComic, colors, piece)
                drawMarks(marks, whole.origin, whole.width / (leaf?.width ?: 1f), colors.isDark)
                if (bitmap != null) reader.onDrawn()
            },
        )
        if (reader.isBroken(page)) Unreadable(Modifier.align(Alignment.Center))
        else if (bitmap == null && isCurrent) Patience(Modifier.align(Alignment.Center))
        if (leaf != null && surface.marks?.bookmarksOn(leaf)?.isNotEmpty() == true) {
            Ribbon(Modifier.align(Alignment.TopEnd).padding(end = margins.calculateEndPadding(LocalLayoutDirection.current)), margins.calculateTopPadding() - 4.dp)
        }
    }
}

// --- Two pages side by side ------------------------------------------------

/** The cover stands alone; after it, pages go in pairs. A spread is named by its first page. */
private fun spreadOf(page: Int) = if (page <= 0) 0 else page - (page - 1) % 2

private fun nextSpread(start: Int) = if (start == 0) 1 else start + 2

private fun previousSpread(start: Int) = if (start <= 1) 0 else start - 2

/** In reading order. */
private fun PageReader.pagesOf(start: Int) = if (start == 0 || !hasPage(start + 1)) listOf(start) else listOf(start, start + 1)

@Composable
private fun TurningSpreads(
    reader: PageReader, surface: Surface, tapsForward: Boolean, size: IntSize, tint: ColorMatrixColorFilter?, margins: PaddingValues, chrome: Boolean, onChrome: (Boolean) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val start = spreadOf(reader.current)
    val zooms = remember(reader) { HashMap<Int, Zoom>() }
    fun zoomOf(spread: Int) = zooms.getOrPut(spread) { Zoom(size, MAX_ZOOM) }
    LaunchedEffect(start) {
        delay(600)
        zooms.forEach { (spread, zoom) -> if (spread != start) zoom.reset() }
        zooms.keys.retainAll(setOf(previousSpread(start), start, nextSpread(start)))
    }
    surface.selecting.viewport = remember(reader) {
        object : Viewport {
            override fun visible() = emptyList<Shown>()

            override suspend fun advance(direction: Int, step: Int) = false
        }
    }
    val forward = if (reader.isRightToLeft) -1 else 1
    /** Turns by one spread in reading order. */
    fun turn(direction: Int): Boolean {
        val here = spreadOf(reader.current)
        val target = if (direction > 0) nextSpread(here).takeIf(reader::hasPage) else previousSpread(here).takeIf { here > 0 }
        target?.let(reader::scrolledTo)
        return target != null
    }
    val isChrome by rememberUpdatedState(chrome)
    val show by rememberUpdatedState(onChrome)
    val middle = remember(reader) { MiddleTap(scope, { show(!isChrome) }) { point -> show(false); zoomOf(spreadOf(reader.current)).toggle(scope, point) } }
    var tapped by remember { mutableStateOf(Offset.Zero) }
    val after = nextSpread(start).takeIf(reader::hasPage)
    val before = previousSpread(start).takeIf { start > 0 }
    Box(Modifier.fillMaxSize().zooming(zoomOf(start), scope, isFree = false) { false }) {
        PageTurner(
            if (forward > 0) before else after, start, if (forward > 0) after else before,
            onTurn = {
                onChrome(false)
                turn(it * forward)
            },
            onTap = { tapped = it; false },
            onMiddleTap = { middle.tap(tapped) },
            gestures = Modifier,
            turns = remember(surface.turns, forward) { surface.turns.map { it * forward } },
            left = if (tapsForward) forward else -1,
            right = if (tapsForward) forward else 1,
        ) { spread -> SpreadSheet(reader, spread, zoomOf(spread), surface, size, tint, margins, isCurrent = spread == start, turn = ::turn) }
    }
}

@Composable
private fun SpreadSheet(
    reader: PageReader, start: Int, zoom: Zoom, surface: Surface, size: IntSize, tint: ColorMatrixColorFilter?, margins: PaddingValues, isCurrent: Boolean,
    turn: (Int) -> Boolean,
) {
    val colors = palette
    val pages = reader.pagesOf(start)
    // From left to right on the screen.
    val shown = if (reader.isRightToLeft) pages.reversed() else pages
    LaunchedEffect(start) {
        if (!isCurrent) delay(NEIGHBOR)
        pages.forEach { reader.measure(it) }
    }
    val fits = if (shown.size == 1) listOf(fit(reader, shown[0], size)) else shown.map { fit(reader, it, IntSize(size.width / 2, size.height)) }
    // Two pages meet in the middle; one alone is in the middle.
    val places = if (shown.size == 1) {
        listOf(Offset((size.width - fits[0].width) / 2f, (size.height - fits[0].height) / 2f))
    } else {
        listOf(
            Offset(size.width / 2f - fits[0].width, (size.height - fits[0].height) / 2f),
            Offset(size.width / 2f, (size.height - fits[1].height) / 2f),
        )
    }
    val pieces = shown.mapIndexed { i, page -> reader.whole(page, fits[i].width) }
    val isMeasured = pages.all(reader::isMeasured)
    val bitmaps = remember(start) { mutableStateMapOf<Piece, Bitmap>() }
    val details = remember(start) { mutableStateMapOf<Int, Detail>() }
    LaunchedEffect(pieces, isMeasured, isCurrent) {
        if (!isMeasured) return@LaunchedEffect
        if (!isCurrent) delay(NEIGHBOR)
        for (piece in pieces) if (piece !in bitmaps) reader.picture(piece)?.let { bitmaps[piece] = it }
    }
    LaunchedEffect(pieces, isCurrent) {
        if (!isCurrent) return@LaunchedEffect
        snapshotFlow { Triple(zoom.isMoving, zoom.scale, zoom.origin) }.collectLatest { (isMoving, scale, origin) ->
            if (isMoving) return@collectLatest
            delay(60)
            shown.forEachIndexed { i, page ->
                val at = origin + places[i] * scale
                val area = RectF(0f, 0f, size.width.toFloat(), size.height.toFloat()).apply { offset(-at.x, -at.y) }
                val detail = sharper(reader, page, fits[i].width, scale, area)
                if (detail != null) details[page] = detail else details.remove(page)
            }
        }
    }
    for (piece in pieces) key(piece) { Holding(reader, bitmaps[piece]) }
    for (page in shown) key(page) { Holding(reader, details[page]?.bitmap) }
    val description = pages.joinToString(" and ", "Page${if (pages.size > 1) "s" else ""} ") { "${it + 1}" }
    val semantics = if (isCurrent) {
        Modifier.semantics {
            contentDescription = description
            customActions = listOf(
                CustomAccessibilityAction("Next pages") { turn(1) },
                CustomAccessibilityAction("Previous pages") { turn(-1) },
            )
        }
    } else {
        Modifier.clearAndSetSemantics {}
    }
    Box(Modifier.fillMaxSize().drawBehind { drawRect(colors.paper) }.then(semantics)) {
        Box(
            Modifier.fillMaxSize().clipToBounds().drawBehind {
                shown.forEachIndexed { i, page ->
                    val at = zoom.origin + places[i] * zoom.scale
                    drawPage(at, fits[i].width * zoom.scale, fits[i].height * zoom.scale, bitmaps[pieces[i]], details[page], tint, isComic = true, colors)
                }
                if (pieces.any { it in bitmaps }) reader.onDrawn()
            },
        )
        if (pages.all(reader::isBroken)) Unreadable(Modifier.align(Alignment.Center))
        else if (isCurrent && pieces.none { it in bitmaps }) Patience(Modifier.align(Alignment.Center))
        val marked = pages.any { page -> reader.leaf(page)?.let { surface.marks?.bookmarksOn(it)?.isNotEmpty() } == true }
        if (marked) Ribbon(Modifier.align(Alignment.TopEnd).padding(end = margins.calculateEndPadding(LocalLayoutDirection.current)), margins.calculateTopPadding() - 4.dp)
    }
}

/** Keeps a picture in memory while it is shown. */
@Composable
private fun Holding(reader: PageReader, picture: Bitmap?) {
    if (picture == null) return
    DisposableEffect(picture) {
        reader.hold(picture)
        onDispose { reader.release(picture) }
    }
}

@Composable
private fun Unreadable(modifier: Modifier) = Words("This page is damaged.", Type.body, modifier, palette.muted)

/** Says why there is nothing to see, but only once the wait is noticeable. */
@Composable
private fun Patience(modifier: Modifier) {
    var isSlow by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(800)
        isSlow = true
    }
    if (isSlow) Words("Drawing a detailed page", Type.body, modifier, palette.muted)
}

private fun pageDescription(reader: PageReader, page: Int) = "Page ${page + 1}. ${reader.leaf(page)?.text.orEmpty()}"

/** Draws the part of a page in [area], given in pixels of the page at [width] * [scale], if that shows more than there is. */
private suspend fun sharper(reader: PageReader, page: Int, width: Int, scale: Float, area: RectF): Detail? {
    val wanted = reader.useful(page, (width * scale).roundToInt())
    if (wanted <= width * 1.05f) return null
    val ratio = wanted / (width * scale)
    val height = (wanted * reader.proportion(page)).roundToInt()
    val part = Rect(
        floor(area.left * ratio).toInt().coerceIn(0, wanted), floor(area.top * ratio).toInt().coerceIn(0, height),
        ceil(area.right * ratio).toInt().coerceIn(0, wanted), ceil(area.bottom * ratio).toInt().coerceIn(0, height),
    )
    if (part.width() < 2 || part.height() < 2) return null
    val piece = Piece(page, wanted, part)
    return reader.picture(piece, keeps = false)?.let { Detail(piece, it) }
}

/**
 * [width] and [height] are those of the whole page on the screen, starting
 * at [origin]. [bitmap] shows [piece] of it, or all of it if that is null.
 */
private fun DrawScope.drawPage(
    origin: Offset, width: Float, height: Float, bitmap: Bitmap?, detail: Detail?, tint: ColorMatrixColorFilter?, isComic: Boolean, colors: Palette,
    piece: Piece? = null,
) = drawIntoCanvas { canvas ->
    PICTURE.colorFilter = tint
    val area = RectF(origin.x, origin.y, origin.x + width, origin.y + height)
    if (piece != null) {
        val ratio = width / piece.width
        area.set(piece.area.left * ratio, piece.area.top * ratio, piece.area.right * ratio, piece.area.bottom * ratio)
        area.offset(origin.x, origin.y)
    }
    if (bitmap != null && !bitmap.isRecycled) {
        canvas.nativeCanvas.drawBitmap(bitmap, null, area, PICTURE)
    } else if (!isComic) {
        // An empty sheet is less of a surprise than nothing.
        BLANK.color = if (tint != null) colors.paper.value.toArgb() else android.graphics.Color.WHITE
        canvas.nativeCanvas.drawRect(area, BLANK)
    }
    if (detail != null && !detail.bitmap.isRecycled) {
        val ratio = width / detail.piece.width
        val part = detail.piece.area
        area.set(part.left * ratio, part.top * ratio, part.right * ratio, part.bottom * ratio)
        area.offset(origin.x, origin.y)
        canvas.nativeCanvas.drawBitmap(detail.bitmap, null, area, PICTURE)
    }
}

private fun ULong.toArgb() = (this shr 32).toInt()

/** Over the page, but letting the letters through. */
private fun DrawScope.drawMarks(marks: List<Mark>, origin: Offset, scale: Float, isDark: Boolean) {
    if (marks.isEmpty()) return
    MARKER.blendMode = if (isDark) AndroidBlendMode.SRC_OVER else AndroidBlendMode.MULTIPLY
    val corner = 2.dp.toPx()
    drawIntoCanvas {
        for (mark in marks) for (area in mark.areas) {
            val place = RectF(area.left * scale, area.top * scale, area.right * scale, area.bottom * scale)
            place.offset(origin.x, origin.y)
            MARKER.color = mark.color
            it.nativeCanvas.drawRoundRect(place, corner, corner, MARKER)
            if (mark.underline != 0) {
                MARKER.color = mark.underline
                it.nativeCanvas.drawRect(place.left, place.bottom - 1.5.dp.toPx(), place.right, place.bottom, MARKER)
            }
        }
    }
}

// --- Scrolling -------------------------------------------------------------

/** Very long pages, as in web comics, are shown in slices. */
private class Slice(val page: Int, val number: Int, val top: Int, val height: Int, val isLast: Boolean) {
    val key get() = "$page:$number"
}

private fun slices(reader: PageReader, size: IntSize): List<Slice> = buildList {
    for (page in 0 until reader.count) {
        val height = (size.width * reader.proportion(page)).roundToInt().coerceAtLeast(1)
        val step = if (height <= size.height * 3 / 2) height else size.height
        var top = 0
        var number = 0
        while (top < height) {
            val here = min(step, height - top)
            add(Slice(page, number++, top, here, isLast = top + here >= height))
            top += here
        }
    }
}

@Composable
private fun ScrollingPages(
    reader: PageReader, surface: Surface, size: IntSize, tint: ColorMatrixColorFilter?, margins: PaddingValues, chrome: Boolean, onChrome: (Boolean) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val haptics = LocalHapticFeedback.current
    val gap = if (reader.isComic) 0.dp else 10.dp
    key(reader.jumps) {
        val slices by remember { derivedStateOf { slices(reader, size) } }
        val state = remember { LazyListState(slices.indexOfFirst { it.page == reader.current }.coerceAtLeast(0)) }
        val zoom = remember { Zoom(size, MAX_ZOOM) }
        val details = remember { mutableStateMapOf<Int, Detail>() }

        /** Every page on screen, and where it starts in the unscaled list. */
        fun onScreen(): Map<Int, Int> {
            val out = LinkedHashMap<Int, Int>()
            val info = state.layoutInfo
            for (item in info.visibleItemsInfo) {
                val slice = slices.getOrNull(item.index) ?: continue
                out.getOrPut(slice.page) { item.offset - info.viewportStartOffset - slice.top }
            }
            return out
        }
        LaunchedEffect(Unit) {
            snapshotFlow { state.layoutInfo }.drop(1).collect { info ->
                // The page in the middle of the screen is the one being read.
                val middle = (info.viewportStartOffset + info.viewportEndOffset) / 2
                val item = info.visibleItemsInfo.lastOrNull { it.offset <= middle } ?: return@collect
                val atEnd = !state.canScrollForward
                slices.getOrNull(if (atEnd) slices.lastIndex else item.index)?.let { reader.scrolledTo(it.page) }
            }
        }
        Scrolling(surface.auto, state) { zoom.scale }
        LaunchedEffect(surface.turns) {
            surface.turns.collect { launch { state.animateScrollBy(it * size.height * SCREENFUL / zoom.scale) } }
        }
        LaunchedEffect(Unit) {
            snapshotFlow { state.isScrollInProgress }.filter { it }.collect { onChrome(false) }
        }
        LaunchedEffect(Unit) {
            snapshotFlow { Triple(zoom.isMoving || state.isScrollInProgress, zoom.scale to zoom.origin, state.firstVisibleItemIndex to state.firstVisibleItemScrollOffset) }
                .collectLatest { (isMoving, _, _) ->
                    if (isMoving) return@collectLatest
                    delay(60)
                    val pages = onScreen()
                    details.keys.retainAll(pages.keys)
                    for ((page, top) in pages) {
                        val origin = zoom.origin + Offset(0f, top * zoom.scale)
                        val area = RectF(0f, 0f, size.width.toFloat(), size.height.toFloat()).apply { offset(-origin.x, -origin.y) }
                        val detail = sharper(reader, page, size.width, zoom.scale, area)
                        if (detail != null) details[page] = detail else details.remove(page)
                    }
                }
        }
        // At either end the list cannot scroll, so the enlarged view itself moves.
        val ends = remember {
            object : NestedScrollConnection {
                override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
                    if (!zoom.isZoomed || available.y == 0f) return Offset.Zero
                    val before = zoom.origin.y
                    zoom.change(Offset.Zero, Offset(0f, available.y * zoom.scale), 1f)
                    return Offset(0f, (zoom.origin.y - before) / zoom.scale)
                }
            }
        }
        val viewport = remember {
            object : ScrollingViewport {
                override fun visible() = onScreen().mapNotNull { (page, top) ->
                    val leaf = reader.leaf(page) ?: return@mapNotNull null
                    Shown(leaf, zoom.origin + Offset(0f, top * zoom.scale), size.width * zoom.scale / leaf.width)
                }

                override suspend fun advance(direction: Int, step: Int): Boolean {
                    state.scrollBy(direction * with(density) { 5.dp.toPx() } / zoom.scale)
                    return false
                }
            }
        }
        surface.selecting.viewport = viewport
        val isChrome by rememberUpdatedState(chrome)
        val show by rememberUpdatedState(onChrome)
        val latest by rememberUpdatedState(surface)
        val middle = remember { MiddleTap(scope, { show(!isChrome) }) { point -> show(false); zoom.toggle(scope, point) } }
        Box(
            Modifier
                .fillMaxSize()
                .clipToBounds()
                .zooming(zoom, scope, isFree = true) { surface.selecting.isHeld }
                .pointerInput(Unit) {
                    detectTapGestures(onLongPress = {}) { position ->
                        val shown = viewport.visible().lastOrNull { it.origin.y <= position.y }
                        if (shown == null || !touch(shown, position, reader, latest, isChrome)) middle.tap(position)
                    }
                }
                .selecting(surface.selecting, haptics) { onChrome(false) },
        ) {
            LazyColumn(
                Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        transformOrigin = TransformOrigin(0f, 0f)
                        scaleX = zoom.scale
                        scaleY = zoom.scale
                        translationX = zoom.origin.x
                        translationY = zoom.origin.y
                    }
                    .nestedScroll(ends),
                state,
                userScrollEnabled = !surface.selecting.isHeld,
            ) {
                items(slices, key = { it.key }) { slice ->
                    SliceView(reader, slice, details, surface, size, tint, margins, Modifier.padding(bottom = if (slice.isLast) gap else 0.dp))
                }
            }
        }
    }
}

@Composable
private fun SliceView(
    reader: PageReader, slice: Slice, details: Map<Int, Detail>, surface: Surface, size: IntSize, tint: ColorMatrixColorFilter?, margins: PaddingValues,
    modifier: Modifier,
) {
    val colors = palette
    val page = slice.page
    val isMeasured = reader.isMeasured(page)
    LaunchedEffect(page) { reader.measure(page) }
    val piece = Piece(page, size.width, Rect(0, slice.top, size.width, slice.top + slice.height))
    var bitmap by remember(piece) { mutableStateOf(reader.ready(piece)) }
    LaunchedEffect(piece, isMeasured) {
        if (!isMeasured) return@LaunchedEffect
        // Pages that only fly past are not worth drawing.
        if (bitmap == null) delay(20)
        if (bitmap == null) bitmap = reader.picture(piece)
        reader.readText(page)
    }
    Holding(reader, bitmap)
    Holding(reader, details[page]?.bitmap)
    val leaf = reader.leaf(page)
    val marks = if (leaf != null) marksOn(leaf, surface) else emptyList()
    val description = pageDescription(reader, page)
    val height = with(LocalDensity.current) { slice.height.toDp() }
    Box(
        modifier.fillMaxWidth().height(height).graphicsLayer().then(
            if (slice.number == 0) Modifier.semantics { contentDescription = description } else Modifier,
        ),
    ) {
        Box(
            Modifier.fillMaxSize().clipToBounds().drawBehind {
                drawPage(Offset.Zero, size.width.toFloat(), slice.height.toFloat(), bitmap, null, tint, reader.isComic, colors)
                details[page]?.let { detail ->
                    val whole = size.width * reader.proportion(page)
                    drawPage(Offset(0f, -slice.top.toFloat()), size.width.toFloat(), whole, null, detail, tint, isComic = true, colors)
                }
                drawMarks(marks, Offset(0f, -slice.top.toFloat()), size.width / (leaf?.width ?: 1f), colors.isDark)
                if (bitmap != null) reader.onDrawn()
            },
        )
        if (reader.isBroken(page)) Unreadable(Modifier.align(Alignment.Center))
        else if (bitmap == null) Patience(Modifier.align(Alignment.Center))
        if (slice.number == 0 && leaf != null && surface.marks?.bookmarksOn(leaf)?.isNotEmpty() == true) {
            Ribbon(Modifier.align(Alignment.TopEnd).padding(end = margins.calculateEndPadding(LocalLayoutDirection.current)), 28.dp)
        }
    }
}

private const val MAX_ZOOM = 6f

/** Head start of the page being read over the pages around it. */
private const val NEIGHBOR = 40L
private val PICTURE = Paint(Paint.FILTER_BITMAP_FLAG)
private val BLANK = Paint()
private val MARKER = Paint(Paint.ANTI_ALIAS_FLAG)
