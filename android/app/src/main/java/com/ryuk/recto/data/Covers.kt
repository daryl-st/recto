package com.ryuk.recto.data

import android.content.Context
import android.graphics.Bitmap
import android.util.LruCache
import androidx.compose.runtime.mutableStateMapOf
import com.ryuk.recto.layout.decodeBitmap
import com.ryuk.recto.layout.forScreen
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Small copies of book covers, named after the book's id. */
class Covers(context: Context) {
    private val folder = File(context.filesDir, "covers").apply { mkdirs() }
    private val decoder = Dispatchers.IO.limitedParallelism(3)
    private val cache = object : LruCache<Pair<Long, Int>, Bitmap>(CACHE) {
        override fun sizeOf(key: Pair<Long, Int>, value: Bitmap) = value.allocationByteCount
    }

    /** Counts covers saved since the app started, so the shelf can show them. */
    val saved = mutableStateMapOf<Long, Int>()

    fun exists(id: Long) = file(id).exists()

    fun ready(id: Long, width: Int): Bitmap? = cache[id to width]

    suspend fun load(id: Long, width: Int): Bitmap? = ready(id, width) ?: withContext(decoder) {
        val file = file(id)
        if (!file.exists()) return@withContext null
        decodeBitmap(file.readBytes(), width)?.forScreen()
    }?.also { cache.put(id to width, it) }

    /** Slow; not for the main thread. Returns false if it is not an image. */
    fun save(id: Long, image: ByteArray): Boolean {
        val bitmap = decodeBitmap(image, WIDTH) ?: return false
        // Written aside first, so a half-written file is never shown.
        val draft = File.createTempFile("cover", null, folder)
        try {
            draft.outputStream().use { bitmap.compress(Bitmap.CompressFormat.JPEG, 86, it) }
            return draft.renameTo(file(id))
        } catch (_: IOException) {
            return false
        } finally {
            bitmap.recycle()
            draft.delete()
        }
    }

    fun markSaved(id: Long) {
        saved[id] = (saved[id] ?: 0) + 1
    }

    fun trim(hard: Boolean) = cache.trimToSize(if (hard) 0 else cache.size() / 2)

    /** Book ids are reused, so a forgotten book's cover must go at once. */
    fun delete(id: Long) {
        file(id).delete()
        for (key in cache.snapshot().keys) if (key.first == id) cache.remove(key)
    }

    private fun file(id: Long) = File(folder, "$id.jpg")

    private companion object {
        const val WIDTH = 480
        const val CACHE = 16 * 1024 * 1024
    }
}
