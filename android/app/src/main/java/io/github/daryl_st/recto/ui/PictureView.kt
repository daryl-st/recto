package io.github.daryl_st.recto.ui

import android.graphics.Bitmap
import android.graphics.Paint
import android.graphics.RectF
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntSize
import io.github.daryl_st.recto.layout.ImageItem
import kotlin.math.min
import kotlin.math.roundToInt

/** One picture on the whole screen: two fingers or two taps enlarge it, one tap closes it. */
@Composable
fun PictureView(image: ImageItem, reader: Reader, onClose: () -> Unit) {
    val size = LocalWindowInfo.current.containerSize
    if (size.width <= 0 || size.height <= 0) return
    val scope = rememberCoroutineScope()
    val close by rememberUpdatedState(onClose)
    val zoom = remember(image, size) {
        Zoom(size, LIMIT).also {
            val scale = min(size.width.toFloat() / image.width, size.height.toFloat() / image.height)
            it.content = IntSize((image.width * scale).roundToInt(), (image.height * scale).roundToInt())
        }
    }
    // The one on the page, until a sharper one is ready.
    var bitmap by remember(image) { mutableStateOf<Bitmap?>(reader.ready(listOf(image))[image]) }
    LaunchedEffect(image) { reader.largePicture(image)?.let { bitmap = it } }
    val taps = remember(zoom) { MiddleTap(scope, { close() }) { zoom.toggle(scope, it) } }
    BackHandler(onBack = onClose)
    Box(
        Modifier
            .fillMaxSize()
            .background(palette.paper)
            .zooming(zoom, scope, isFree = false) { false }
            .pointerInput(taps) { detectTapGestures(onTap = taps::tap) }
            .semantics {
                contentDescription = image.alt.ifBlank { "Picture" }
                onClick("Close") { close(); true }
            }
            .drawBehind {
                val picture = bitmap ?: return@drawBehind
                val (x, y) = zoom.origin
                val area = RectF(x, y, x + zoom.content.width * zoom.scale, y + zoom.content.height * zoom.scale)
                drawIntoCanvas { it.nativeCanvas.drawBitmap(picture, null, area, PAINT) }
            },
    )
}

/** Two fingers moving apart on a picture, which [onPinch] takes if there is one. */
fun Modifier.pinching(onPinch: (Offset) -> Boolean): Modifier = pointerInput(Unit) {
    awaitEachGesture {
        awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        var apart = 1f
        var isTaken = false
        do {
            val event = awaitPointerEvent(PointerEventPass.Initial)
            if (event.changes.count { it.pressed } >= 2 && !isTaken) {
                apart *= event.calculateZoom()
                val center = event.calculateCentroid(useCurrent = false)
                if (apart > 1.08f && center != Offset.Unspecified) isTaken = onPinch(center)
            }
            if (isTaken) event.changes.forEach { it.consume() }
        } while (event.changes.any { it.pressed })
    }
}

private const val LIMIT = 8f
private val PAINT = Paint(Paint.FILTER_BITMAP_FLAG)
