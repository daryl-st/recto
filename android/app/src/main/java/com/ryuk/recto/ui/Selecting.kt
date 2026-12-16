package com.ryuk.recto.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import com.ryuk.recto.core.Definition
import com.ryuk.recto.layout.Sheet
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest

/** Selected text, as chapter offsets. [editing] is the id of the highlight it belongs to, or 0. */
data class Selection(val chapter: Int, val start: Int, val end: Int, val editing: Long = 0)

/** A page, where its content starts on the screen, and how much it is enlarged there. */
class Shown(val page: Sheet, val origin: Offset, val scale: Float = 1f) {
    val height get() = page.height * scale
    fun inside(point: Offset) = (point - origin) / scale
    fun areas(from: Int, to: Int) = page.areas(from, to).map {
        Rect(it.left * scale, it.top * scale, it.right * scale, it.bottom * scale).translate(origin)
    }
}

/** One end of the selection: the bottom corner of a letter, and whether the handle hangs to the left of it. */
class End(val point: Offset, val isLeft: Boolean)

/** What is on screen, whether pages turn or scroll. */
interface Viewport {
    /** From top to bottom. */
    fun visible(): List<Shown>

    /** Moves on while a finger selects past the edge. [step] counts frames at the edge. */
    suspend fun advance(direction: Int, step: Int): Boolean
}

class Selecting {
    var selection by mutableStateOf<Selection?>(null)

    /** Changes less often than [selection], which follows the finger. */
    val isActive by derivedStateOf { selection != null }
    val isHeld by derivedStateOf { finger != null }
    var viewport: Viewport? = null

    /** The place being dragged, on screen. The menu waits until it is let go. */
    var finger by mutableStateOf<Offset?>(null)
        private set
    private var anchor = 0..0
    private var part = Part.Words

    private enum class Part { Words, Start, End }

    fun clear() {
        selection = null
        finger = null
    }

    /** Selects the word at a point. */
    fun begin(point: Offset, slack: Float): Boolean {
        val shown = viewport?.visible()?.firstOrNull { point.y >= it.origin.y && point.y < it.origin.y + it.height } ?: return false
        val local = shown.inside(point)
        anchor = shown.page.wordAt(local.x, local.y, slack / shown.scale) ?: return false
        selection = Selection(shown.page.chapter, anchor.first, anchor.last)
        part = Part.Words
        finger = point
        return true
    }

    fun grab(isStart: Boolean, point: Offset) {
        part = if (isStart) Part.Start else Part.End
        finger = point
    }

    fun moveTo(point: Offset) {
        if (finger == null) return
        finger = point
        val current = selection ?: return
        val pages = viewport?.visible()?.filter { it.page.chapter == current.chapter }.orEmpty()
        val shown = pages.lastOrNull { it.origin.y <= point.y } ?: pages.firstOrNull() ?: return
        val local = shown.inside(point)
        val offset = shown.page.offsetNear(local.x, local.y) ?: return
        extend(shown.page, offset)
    }

    private fun extend(page: Sheet, offset: Int) {
        val current = selection ?: return
        selection = when (part) {
            Part.Words -> {
                val word = page.wordAt(offset) ?: offset..offset
                current.copy(start = min(anchor.first, word.first), end = max(anchor.last, word.last))
            }
            Part.Start -> current.copy(start = min(offset, current.end - 1))
            Part.End -> current.copy(end = max(offset, current.start + 1))
        }
    }

    fun release() {
        finger = null
    }

    /** Where the selected text is on screen, or null if none of it is. */
    fun bounds(): Rect? {
        val areas = areas()
        return Rect(0f, areas.firstOrNull()?.top ?: return null, 0f, areas.last().bottom)
    }

    /** Null if that end is not on screen. */
    fun end(isStart: Boolean): End? {
        val current = selection ?: return null
        val offset = if (isStart) current.start else current.end - 1
        for (shown in viewport?.visible().orEmpty()) {
            val page = shown.page
            if (page.chapter != current.chapter || offset < page.start || offset >= page.end) continue
            // Only a space at the end of a line has no area of its own.
            val area = shown.areas(offset, offset + 1).firstOrNull()
                ?: shown.areas(current.start, current.end).let { if (isStart) it.firstOrNull() else it.lastOrNull() } ?: continue
            val isLeft = isStart != page.isRightToLeftAt(offset)
            return End(Offset(if (isLeft) area.left else area.right, area.bottom), isLeft)
        }
        return null
    }

    private fun areas(): List<Rect> {
        val current = selection ?: return emptyList()
        return viewport?.visible().orEmpty().filter { it.page.chapter == current.chapter }.flatMap { it.areas(current.start, current.end) }
    }

    /** Runs while a finger is down. */
    suspend fun followEdges(height: Float, edge: Float) {
        var held = 0
        var waits = false
        while (true) {
            withFrameMillis {}
            val point = finger ?: return
            val direction = if (point.y > height - edge) 1 else if (point.y < edge) -1 else 0
            // A turned page waits until the finger has left the edge.
            if (direction == 0) waits = false
            held = if (direction == 0 || waits) 0 else held + 1
            if (held == 0) continue
            val current = selection ?: return
            if (viewport?.advance(direction, held) == true) {
                waits = true
                val page = viewport?.visible()?.firstOrNull()?.page ?: continue
                if (page.chapter == current.chapter) extend(page, if (direction > 0) page.start else page.end - 1)
            } else if (viewport is ScrollingViewport) {
                moveTo(point)
            }
        }
    }
}

/** Marks a viewport whose text moves beneath a resting finger. */
interface ScrollingViewport : Viewport

/** Press and hold to select a word; keep moving to select more. */
fun Modifier.selecting(state: Selecting, haptics: HapticFeedback, onBegin: () -> Unit): Modifier = pointerInput(state) {
    detectDragGesturesAfterLongPress(
        onDragStart = { point ->
            if (state.begin(point, 16.dp.toPx())) {
                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                onBegin()
            }
        },
        onDragEnd = state::release,
        onDragCancel = state::release,
    ) { change, _ ->
        change.consume()
        state.moveTo(change.position)
    }
}

/** Handles and the menu, above the page. */
@Composable
fun SelectionLayer(
    state: Selecting,
    height: Float,
    /** Space at the top and bottom that has no text. */
    edge: Float,
    marks: Marks?,
    /** Looks up the selected text. */
    define: suspend (Selection) -> List<Definition>,
    onDefine: (List<Definition>) -> Unit,
    /** Where a selected name was met before, if it looks like one. */
    whoIs: suspend (Selection) -> Named?,
    onWhoIs: (Named) -> Unit,
    reader: OpenBook?,
    onNote: (Selection) -> Unit,
    onCopy: (Selection) -> Unit,
    onShare: (Selection) -> Unit,
    onSearch: (Selection) -> Unit,
) {
    if (!state.isActive) return
    val isHeld = state.isHeld
    LaunchedEffect(isHeld) { if (isHeld) state.followEdges(height, edge) }
    Handle(state, isStart = true) { marks?.resized(state) }
    Handle(state, isStart = false) { marks?.resized(state) }
    var meaning by remember(state) { mutableStateOf<Pair<Selection, List<Definition>>?>(null) }
    var named by remember(state) { mutableStateOf<Named?>(null) }
    val search by rememberUpdatedState(define)
    val find by rememberUpdatedState(whoIs)
    // Starts while the finger is still down, so that the menu appears complete.
    LaunchedEffect(state) {
        snapshotFlow { state.selection }.collectLatest { chosen ->
            named = null
            val found = chosen?.let { it to search(it) }
            meaning = found
            // Looking through the book takes a moment: not for every move of a handle.
            if (chosen != null) delay(150)
            named = chosen?.let { find(it) }?.takeIf { isName(it.mentions, found?.second.orEmpty()) }
        }
    }
    if (isHeld) return
    val selection = state.selection ?: return
    val gap = with(LocalDensity.current) { 10.dp.toPx() }
    val handle = with(LocalDensity.current) { 30.dp.toPx() }
    val shape = RoundedCornerShape(16.dp)
    Column(
        Modifier
            .layout { measurable, constraints ->
                val menu = measurable.measure(constraints.copy(minWidth = 0, minHeight = 0))
                layout(constraints.maxWidth, constraints.maxHeight) {
                    val text = state.bounds() ?: return@layout
                    val above = text.top - gap - menu.height
                    val below = text.bottom + handle + gap
                    val y = when {
                        above >= edge / 2 -> above
                        below + menu.height <= height - edge / 2 -> below
                        else -> (height - menu.height) / 2
                    }
                    menu.place((constraints.maxWidth - menu.width) / 2, y.roundToInt())
                }
            }
            .clip(shape)
            .background(palette.surface)
            .border(1.dp, palette.line, shape)
            // Touches between the buttons must not reach the page.
            .pointerInput(Unit) { detectDragGestures { change, _ -> change.consume() } }
            .clickable(enabled = false) {}
            .padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        val old = marks?.all?.firstOrNull { it.id == selection.editing }
        val name = named?.takeIf { it.selection == selection }
        if (name != null) {
            FirstMention(name, reader) { onWhoIs(name) }
        } else {
            meaning?.takeIf { it.first == selection }?.let { (_, found) -> FirstMeaning(found) { onDefine(found) } }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            palette.markers.forEachIndexed { index, marker ->
                val isChosen = old?.color?.toInt() == index
                Dot(marker, "${MARKER_NAMES[index]} highlight", isChosen) {
                    marks?.highlight(selection, color = index)
                    state.clear()
                }
            }
            if (old != null) {
                IconButton("Remove highlight", onClick = { marks.remove(old); state.clear() }, draw = BinIcon)
            }
        }
        Row {
            SmallButton(if (old?.note.isNullOrEmpty()) "Note" else "Edit note") { onNote(selection) }
            SmallButton("Copy") { onCopy(selection) }
            SmallButton("Search") { onSearch(selection) }
            SmallButton("Share") { onShare(selection) }
        }
    }
}

/** A highlight follows its handles. */
private fun Marks.resized(state: Selecting) {
    val selection = state.selection ?: return
    if (selection.editing != 0L) highlight(selection)
}

@Composable
private fun Dot(color: Color, label: String, isChosen: Boolean, onClick: () -> Unit) {
    val ring = palette.ink
    Box(
        Modifier
            .size(48.dp)
            .clip(CircleShape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics {
                contentDescription = label
                selected = isChosen
            },
        Alignment.Center,
    ) {
        Canvas(Modifier.size(26.dp)) {
            drawCircle(color)
            if (isChosen) drawCircle(ring, size.minDimension / 2 + 4.dp.toPx(), style = androidx.compose.ui.graphics.drawscope.Stroke(1.75.dp.toPx()))
        }
    }
}

@Composable
private fun SmallButton(text: String, onClick: () -> Unit) {
    Box(
        Modifier.clip(CircleShape).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 14.dp, vertical = 14.dp),
        Alignment.Center,
    ) { Words(text, Type.label) }
}

/** A drop that hangs from the edge of the selection. */
@Composable
private fun Handle(state: Selecting, isStart: Boolean, onDone: () -> Unit) {
    val color = palette.accent
    Canvas(
        Modifier
            .offset {
                val end = state.end(isStart) ?: return@offset IntOffset(-10_000, 0)
                IntOffset((end.point.x - if (end.isLeft) 48.dp.toPx() else 0f).roundToInt(), end.point.y.roundToInt())
            }
            .size(48.dp)
            .pointerInput(state, isStart) {
                // The letter is above the finger, and stays at the same distance.
                var point = Offset.Zero
                detectDragGestures(
                    onDragStart = {
                        val end = state.end(isStart)
                        if (end != null) {
                            point = end.point - Offset(0f, 8.dp.toPx())
                            state.grab(isStart, point)
                        }
                    },
                    onDragEnd = { state.release(); onDone() },
                    onDragCancel = { state.release(); onDone() },
                ) { change, moved ->
                    change.consume()
                    point += moved
                    state.moveTo(point)
                }
            }
            .semantics { contentDescription = if (isStart) "Start of selection" else "End of selection" },
    ) {
        val isLeft = state.end(isStart)?.isLeft ?: return@Canvas
        val radius = 10.dp.toPx()
        val center = Offset(if (isLeft) size.width - radius else radius, radius)
        drawCircle(color, radius, center)
        // The square corner points at the letter.
        drawRect(color, Offset(if (isLeft) center.x else 0f, 0f), Size(radius, radius))
    }
}
