package io.github.daryl_st.recto.layout

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.core.graphics.scale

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
