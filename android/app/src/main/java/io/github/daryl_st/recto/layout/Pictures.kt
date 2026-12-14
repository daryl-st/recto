package io.github.daryl_st.recto.layout

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.core.graphics.scale
import kotlin.math.sqrt

/**
 * Decodes a picture to fit [width] and, if given, exactly [height]. Small
 * pictures are not enlarged unless a height is given.
 */
fun decodeBitmap(bytes: ByteArray, width: Int, height: Int = 0): Bitmap? = runCatching {
    val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
    if (options.outWidth <= 0) return null
    var sample = 1
    while (options.outWidth / (sample * 2) >= width) sample *= 2
    options.inJustDecodeBounds = false
    options.inSampleSize = sample
    val decoded = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options) ?: return null
    when {
        height > 0 -> decoded.resized(width, height)
        decoded.width <= width -> decoded
        else -> decoded.resized(width, (decoded.height.toLong() * width / decoded.width).toInt().coerceAtLeast(1))
    }
}.getOrNull()

/** Moves the pixels to graphics memory, ready to draw without a pause. */
fun Bitmap.forScreen(): Bitmap = copy(Bitmap.Config.HARDWARE, false)?.also { recycle() } ?: this

// Originals are freed at once: waiting for the garbage collector would pile
// up a hundred megabytes while scrolling through covers.
private fun Bitmap.resized(width: Int, height: Int) = scale(width, height).also { if (it !== this) recycle() }

/** Decodes a picture at its own size, or as large as memory and the graphics chip allow. */
fun decodeLarge(bytes: ByteArray): Bitmap? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    val (width, height) = bounds.outWidth.toDouble() to bounds.outHeight.toDouble()
    if (width <= 0 || height <= 0) return null
    val scale = minOf(1.0, sqrt(MAX_PIXELS / (width * height)), MAX_SIDE / maxOf(width, height))
    return decodeBitmap(bytes, (width * scale).toInt().coerceAtLeast(1))
}

private const val MAX_PIXELS = 8_000_000.0
private const val MAX_SIDE = 4096.0
