package io.github.daryl_st.recto.data

import android.content.Context
import android.util.Log
import io.github.daryl_st.recto.core.BookException
import io.github.daryl_st.recto.core.Definition
import io.github.daryl_st.recto.core.Dictionary
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The English dictionary inside the app. It is opened at the first lookup, and never copied. */
class Lookup(private val context: Context) {
    private val dictionary by lazy {
        // Stored without compression, so a lookup reads only the few parts it needs.
        context.assets.openFd("dictionary/en.dict").use { file ->
            Dictionary.open(file.parcelFileDescriptor.dup().detachFd(), file.startOffset.toULong(), file.length.toULong())
        }
    }

    /** Everything about a word or short phrase in any of its forms. */
    suspend fun find(text: String): List<Definition> {
        val word = text.trim()
        if (word.isEmpty() || word.length > 60 || word.count(Char::isWhitespace) > 3) return emptyList()
        return withContext(Dispatchers.IO) {
            val started = System.nanoTime()
            try {
                dictionary.lookUp(word).also { Log.i("RectoPerf", "looked up in ${(System.nanoTime() - started) / 1_000} µs") }
            } catch (e: BookException) {
                Log.w("Recto", "dictionary failed", e)
                emptyList()
            } catch (e: IOException) {
                Log.w("Recto", "dictionary is missing", e)
                emptyList()
            }
        }
    }

    suspend fun license(): String = withContext(Dispatchers.IO) {
        context.assets.open("dictionary/LICENSE.txt").use { it.readBytes().decodeToString() }
    }

    companion object {
        /** Whether a book may be in English. Many books do not say. */
        fun suits(language: String?) = language.isNullOrBlank() || language.startsWith("en", ignoreCase = true) || language == "und"
    }
}
