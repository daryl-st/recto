package com.ryuk.recto.data

import android.content.ContentResolver
import android.net.Uri
import android.util.Base64
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.ryuk.recto.core.BookException
import com.ryuk.recto.core.fontInfo
import com.ryuk.recto.layout.Face
import com.ryuk.recto.layout.OwnFont
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Font files that the reader added, copied into the app. Each family has a
 * folder with its name, and the file names say what they contain, so the list
 * is there at once without reading any font.
 */
class OwnFonts(private val folder: File) {
    var all by mutableStateOf(read())
        private set

    /** Why the last files could not be added. */
    var problem by mutableStateOf<String?>(null)
        private set

    /** Copies font files. Returns the family of the last good one. */
    suspend fun add(resolver: ContentResolver, uris: List<Uri>): OwnFont? {
        problem = null
        var failure: String? = null
        val added = withContext(Dispatchers.IO) {
            var family: String? = null
            for (uri in uris) {
                try {
                    family = save(resolver.openInputStream(uri)?.use { it.readUpTo(LARGEST) } ?: throw IOException("too large"))
                } catch (e: BookException.Unsupported) {
                    Log.w("Recto", "not a font", e)
                    failure = "Choose a TTF or OTF font file."
                } catch (e: Exception) {
                    // Whatever a file manager or a broken font may come up with.
                    if (e !is IOException && e !is BookException && e !is SecurityException && e !is IllegalArgumentException) throw e
                    Log.w("Recto", "cannot add a font", e)
                    failure = "That font can’t be used."
                }
            }
            family
        }
        all = withContext(Dispatchers.IO) { read() }
        // Some were fine, so the message must not sound as if nothing was added.
        problem = if (failure != null && added != null) "Some files were left out, as they aren’t fonts that can be used." else failure
        return all.firstOrNull { it.label == added }
    }

    /** Checks the font before keeping it. */
    internal fun save(data: ByteArray): String {
        val info = fontInfo(data)
        val family = File(folder, Base64.encodeToString(info.family.toByteArray(), ENCODING))
        val name = "${info.weight}${if (info.italic) "i" else ""}${if (info.variable) "v" else ""}.ttf"
        folder.mkdirs()
        val draft = File(folder, "draft")
        try {
            draft.writeBytes(data)
            OwnFont(info.family, listOf(Face(draft, info.weight.toInt(), info.italic, info.variable))).build()
            family.mkdirs()
            if (!draft.renameTo(File(family, name))) throw IOException("could not save")
        } finally {
            draft.delete()
        }
        return info.family
    }

    fun remove(font: OwnFont) {
        font.faces.firstOrNull()?.file?.parentFile?.takeIf { it.parentFile == folder }?.deleteRecursively()
        all = read()
    }

    private fun read(): List<OwnFont> = folder.listFiles().orEmpty().mapNotNull { family ->
        val label = try {
            String(Base64.decode(family.name, ENCODING))
        } catch (_: IllegalArgumentException) {
            return@mapNotNull null
        }
        val faces = family.listFiles().orEmpty().mapNotNull { file ->
            NAME.matchEntire(file.name)?.destructured?.let { (weight, italic, variable) ->
                Face(file, weight.toInt(), italic.isNotEmpty(), variable.isNotEmpty())
            }
        }
        if (faces.isEmpty()) null else OwnFont(label, faces.sortedBy { it.file.name })
    }.sortedBy { it.label.lowercase() }

    private companion object {
        /** Fonts for Chinese, Japanese and Korean are large. */
        const val LARGEST = 40 shl 20
        const val ENCODING = Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING
        val NAME = Regex("""(\d{1,4})(i?)(v?)\.ttf""")
    }
}

/** Null if there is more than [limit]. */
private fun java.io.InputStream.readUpTo(limit: Int): ByteArray? {
    val out = ByteArrayOutputStream()
    val part = ByteArray(1 shl 16)
    while (true) {
        val count = read(part)
        if (count < 0) return out.toByteArray()
        if (out.size() + count > limit) return null
        out.write(part, 0, count)
    }
}
