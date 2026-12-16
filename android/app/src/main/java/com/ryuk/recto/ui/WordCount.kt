package com.ryuk.recto.ui

import com.ryuk.recto.speech.Passage

/**
 * Counts the words between two places in the open book, for the reading
 * speed. Keeps where the words of the last few chapters start.
 */
class WordCount(private val reader: OpenBook) {
    private val starts = LinkedHashMap<Int, WordStarts>()

    /**
     * Words from [from] to [to], or null if that is not reading on: going
     * back, or jumping ahead.
     */
    suspend fun between(from: Place, to: Place): Moved? {
        if (to.chapter < from.chapter || (to.chapter == from.chapter && to.offset < from.offset)) return null
        if (to.chapter > from.chapter + 1) return null
        if (to.chapter == from.chapter) return count(from.chapter, from.offset, to.offset)
        return count(from.chapter, from.offset, Int.MAX_VALUE) + count(to.chapter, 0, to.offset)
    }

    private suspend fun count(chapter: Int, from: Int, to: Int): Moved {
        val words = starts[chapter] ?: wordStarts(reader.prose(chapter)).also {
            starts[chapter] = it
            if (starts.size > KEPT) starts.remove(starts.keys.first())
        }
        return Moved(
            lowerBound(words.all, to) - lowerBound(words.all, from),
            lowerBound(words.unspaced, to) - lowerBound(words.unspaced, from),
        )
    }

    private fun lowerBound(values: IntArray, value: Int): Int {
        var low = 0
        var high = values.size
        while (low < high) {
            val middle = (low + high) ushr 1
            if (values[middle] < value) low = middle + 1 else high = middle
        }
        return low
    }

    private companion object {
        const val KEPT = 3
    }
}

/** Words moved past, and how many of them were Chinese or Japanese characters. */
data class Moved(val words: Int, val unspaced: Int) {
    operator fun plus(other: Moved) = Moved(words + other.words, unspaced + other.unspaced)
}

/** Where each word starts, and apart, where each Chinese or Japanese character does. */
class WordStarts(val all: IntArray, val unspaced: IntArray)

/**
 * Where each word starts. In Chinese and Japanese, where words are not
 * spaced, every character counts as one.
 */
fun wordStarts(passages: List<Passage>): WordStarts {
    val out = ArrayList<Int>()
    val characters = ArrayList<Int>()
    for (passage in passages) {
        var inWord = false
        val text = passage.text
        var i = 0
        while (i < text.length) {
            val code = text.codePointAt(i)
            val unspaced = isUnspaced(code)
            val letter = Character.isLetterOrDigit(code)
            if (unspaced || (letter && !inWord)) out += passage.start + i
            if (unspaced) characters += passage.start + i
            // An apostrophe or a hyphen inside a word keeps it one word.
            inWord = letter && !unspaced || (inWord && (code == '\''.code || code == '’'.code || code == '-'.code))
            i += Character.charCount(code)
        }
    }
    return WordStarts(out.toIntArray(), characters.toIntArray())
}

private fun isUnspaced(code: Int) = when (Character.UnicodeScript.of(code)) {
    Character.UnicodeScript.HAN, Character.UnicodeScript.HIRAGANA, Character.UnicodeScript.KATAKANA -> true
    else -> false
}
