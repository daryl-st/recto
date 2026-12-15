package com.ryuk.recto.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

@Composable
fun Words(
    text: String,
    style: TextStyle,
    modifier: Modifier = Modifier,
    color: Color = palette.ink,
    maxLines: Int = Int.MAX_VALUE,
    align: TextAlign = TextAlign.Unspecified,
) = Words(AnnotatedString(text), style, modifier, color, maxLines, align)

@Composable
fun Words(
    text: AnnotatedString,
    style: TextStyle,
    modifier: Modifier = Modifier,
    color: Color = palette.ink,
    maxLines: Int = Int.MAX_VALUE,
    align: TextAlign = TextAlign.Unspecified,
) = BasicText(text, modifier, style.copy(color = color, textAlign = align), maxLines = maxLines, overflow = TextOverflow.Ellipsis)

/** A filled pill; the one loud element on a screen. */
@Composable
fun PrimaryButton(text: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Box(
        modifier
            .clip(CircleShape)
            .background(palette.accent)
            .clickable(role = Role.Button, onClick = onClick)
            .size(width = 176.dp, height = 52.dp),
        Alignment.Center,
    ) { Words(text, Type.label, color = palette.onAccent) }
}

/** Icons are drawn as fine rounded strokes to match the serif type. */
@Composable
fun IconButton(
    label: String,
    modifier: Modifier = Modifier,
    color: Color = palette.ink,
    onClick: () -> Unit,
    draw: DrawScope.(Color) -> Unit,
) {
    Box(
        modifier
            .size(48.dp)
            .clip(CircleShape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        Alignment.Center,
    ) { Canvas(Modifier.size(22.dp)) { draw(color) } }
}

private fun DrawScope.stroke(color: Color, x1: Float, y1: Float, x2: Float, y2: Float) = drawLine(
    color, Offset(size.width * x1, size.height * y1), Offset(size.width * x2, size.height * y2), 1.75.dp.toPx(), StrokeCap.Round,
)

/** A loudspeaker: reading aloud. */
val AloudIcon: DrawScope.(Color) -> Unit = {
    val width = 1.75.dp.toPx()
    val horn = Path().apply {
        moveTo(size.width * 0.08f, size.height * 0.38f)
        lineTo(size.width * 0.26f, size.height * 0.38f)
        lineTo(size.width * 0.5f, size.height * 0.16f)
        lineTo(size.width * 0.5f, size.height * 0.84f)
        lineTo(size.width * 0.26f, size.height * 0.62f)
        lineTo(size.width * 0.08f, size.height * 0.62f)
        close()
    }
    drawPath(horn, it, style = Stroke(width, join = StrokeJoin.Round))
    for (reach in listOf(0.2f, 0.4f)) {
        val wave = androidx.compose.ui.geometry.Size(size.width * reach * 2, size.height * reach * 2)
        drawArc(it, -42f, 84f, false, Offset(size.width * (0.52f - reach), size.height * (0.5f - reach)), wave, style = Stroke(width, cap = StrokeCap.Round))
    }
}

/** An arrow down between two lines: text that moves by itself. */
val ScrollIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.14f, 0.1f, 0.86f, 0.1f)
    stroke(it, 0.5f, 0.3f, 0.5f, 0.88f)
    stroke(it, 0.5f, 0.88f, 0.26f, 0.64f)
    stroke(it, 0.5f, 0.88f, 0.74f, 0.64f)
}

/** A crescent: stopping at bedtime. */
val MoonIcon: DrawScope.(Color) -> Unit = {
    val outer = Path().apply { addOval(androidx.compose.ui.geometry.Rect(size.width * 0.14f, size.height * 0.14f, size.width * 0.86f, size.height * 0.86f)) }
    val bite = Path().apply { addOval(androidx.compose.ui.geometry.Rect(size.width * 0.38f, size.height * 0.02f, size.width * 1.02f, size.height * 0.66f)) }
    drawPath(Path.combine(androidx.compose.ui.graphics.PathOperation.Difference, outer, bite), it, style = Stroke(1.75.dp.toPx(), join = StrokeJoin.Round))
}

val PauseIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.34f, 0.18f, 0.34f, 0.82f)
    stroke(it, 0.66f, 0.18f, 0.66f, 0.82f)
}

val PlayIcon: DrawScope.(Color) -> Unit = {
    val shape = Path().apply {
        moveTo(size.width * 0.28f, size.height * 0.16f)
        lineTo(size.width * 0.82f, size.height * 0.5f)
        lineTo(size.width * 0.28f, size.height * 0.84f)
        close()
    }
    drawPath(shape, it, style = Stroke(1.75.dp.toPx(), join = StrokeJoin.Round))
}

val BackIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.1f, 0.5f, 0.92f, 0.5f)
    stroke(it, 0.1f, 0.5f, 0.42f, 0.18f)
    stroke(it, 0.1f, 0.5f, 0.42f, 0.82f)
}

val ContentsIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.08f, 0.22f, 0.92f, 0.22f)
    stroke(it, 0.08f, 0.5f, 0.92f, 0.5f)
    stroke(it, 0.08f, 0.78f, 0.58f, 0.78f)
}

/** A disc, half light and half dark: how pages look. */
val LookIcon: DrawScope.(Color) -> Unit = {
    val inset = size.width * 0.1f
    drawCircle(it, size.width / 2 - inset, style = Stroke(1.75.dp.toPx()))
    drawArc(it, 90f, 180f, true, Offset(inset, inset), androidx.compose.ui.geometry.Size(size.width - 2 * inset, size.height - 2 * inset))
}

val MinusIcon: DrawScope.(Color) -> Unit = { stroke(it, 0.1f, 0.5f, 0.9f, 0.5f) }

val PlusIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.1f, 0.5f, 0.9f, 0.5f)
    stroke(it, 0.5f, 0.1f, 0.5f, 0.9f)
}

/** Lines that get shorter: order and filters. */
val ArrangeIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.08f, 0.25f, 0.92f, 0.25f)
    stroke(it, 0.24f, 0.5f, 0.76f, 0.5f)
    stroke(it, 0.4f, 0.75f, 0.6f, 0.75f)
}

/** Two sliders: settings. */
val SettingsIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.08f, 0.3f, 0.2f, 0.3f)
    stroke(it, 0.48f, 0.3f, 0.92f, 0.3f)
    stroke(it, 0.08f, 0.7f, 0.52f, 0.7f)
    stroke(it, 0.8f, 0.7f, 0.92f, 0.7f)
    val knob = size.width * 0.12f
    drawCircle(it, knob, Offset(size.width * 0.34f, size.height * 0.3f), style = Stroke(1.75.dp.toPx()))
    drawCircle(it, knob, Offset(size.width * 0.66f, size.height * 0.7f), style = Stroke(1.75.dp.toPx()))
}

/** A tick: done. */
val CheckIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.2f, 0.52f, 0.42f, 0.74f)
    stroke(it, 0.42f, 0.74f, 0.82f, 0.3f)
}

val CloseIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.2f, 0.2f, 0.8f, 0.8f)
    stroke(it, 0.8f, 0.2f, 0.2f, 0.8f)
}

val SearchIcon: DrawScope.(Color) -> Unit = {
    drawCircle(it, size.width * 0.31f, Offset(size.width * 0.42f, size.height * 0.42f), style = Stroke(1.75.dp.toPx()))
    stroke(it, 0.65f, 0.65f, 0.9f, 0.9f)
}

/** Text with a line beside it, like a mark in a margin. */
val NotesIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.14f, 0.14f, 0.14f, 0.86f)
    stroke(it, 0.36f, 0.24f, 0.9f, 0.24f)
    stroke(it, 0.36f, 0.5f, 0.9f, 0.5f)
    stroke(it, 0.36f, 0.76f, 0.66f, 0.76f)
}

/** Bars of different heights, for reading over time. */
/** A ring most of the way round, like a goal: reading. */
val ReadingIcon: DrawScope.(Color) -> Unit = {
    val width = 1.75.dp.toPx()
    val inset = size.width * 0.1f
    val box = Size(size.width - 2 * inset, size.height - 2 * inset)
    drawArc(it.copy(alpha = 0.35f), 0f, 360f, false, Offset(inset, inset), box, style = Stroke(width))
    drawArc(it, -90f, 250f, false, Offset(inset, inset), box, style = Stroke(width, cap = StrokeCap.Round))
}

/** Books standing on a shelf, one leaning: the shelf. */
val ShelfIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.06f, 0.9f, 0.94f, 0.9f)
    stroke(it, 0.18f, 0.84f, 0.18f, 0.22f)
    stroke(it, 0.34f, 0.84f, 0.34f, 0.12f)
    stroke(it, 0.5f, 0.84f, 0.5f, 0.3f)
    stroke(it, 0.66f, 0.84f, 0.86f, 0.2f)
}

val EarlierIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.62f, 0.2f, 0.32f, 0.5f)
    stroke(it, 0.32f, 0.5f, 0.62f, 0.8f)
}

val LaterIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.38f, 0.2f, 0.68f, 0.5f)
    stroke(it, 0.68f, 0.5f, 0.38f, 0.8f)
}

val BinIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.12f, 0.24f, 0.88f, 0.24f)
    stroke(it, 0.38f, 0.1f, 0.62f, 0.1f)
    stroke(it, 0.22f, 0.24f, 0.28f, 0.9f)
    stroke(it, 0.78f, 0.24f, 0.72f, 0.9f)
    stroke(it, 0.28f, 0.9f, 0.72f, 0.9f)
}

val UpIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.2f, 0.64f, 0.5f, 0.34f)
    stroke(it, 0.5f, 0.34f, 0.8f, 0.64f)
}

val DownIcon: DrawScope.(Color) -> Unit = {
    stroke(it, 0.2f, 0.36f, 0.5f, 0.66f)
    stroke(it, 0.5f, 0.66f, 0.8f, 0.36f)
}

/** A ribbon with a notch, hanging from the top edge. */
private fun DrawScope.ribbon() = Path().apply {
    moveTo(size.width * 0.24f, size.height * 0.1f)
    lineTo(size.width * 0.76f, size.height * 0.1f)
    lineTo(size.width * 0.76f, size.height * 0.9f)
    lineTo(size.width * 0.5f, size.height * 0.68f)
    lineTo(size.width * 0.24f, size.height * 0.9f)
    close()
}

val BookmarkIcon: DrawScope.(Color) -> Unit = { drawPath(ribbon(), it, style = Stroke(1.75.dp.toPx(), join = StrokeJoin.Round)) }
val BookmarkedIcon: DrawScope.(Color) -> Unit = { drawPath(ribbon(), it) }
