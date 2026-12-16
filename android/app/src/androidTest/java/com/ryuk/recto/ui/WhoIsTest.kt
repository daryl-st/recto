package com.ryuk.recto.ui

import androidx.test.ext.junit.runners.AndroidJUnit4
import com.ryuk.recto.core.Definition
import com.ryuk.recto.core.Mentions
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class WhoIsTest {
    @Test
    fun namesLookLikeNames() {
        for (name in listOf("Pip", "Miss Havisham", "Isle of Man", "Jean-Luc", "Mr. Darcy")) assertEquals(name, true, looksLikeName(name))
        for (text in listOf("pip", "a", "Pip went home", "Pip and his sister went", "Pip\nJoe", "the Thames")) assertEquals(text, false, looksLikeName(text))
    }

    @Test
    fun ordinaryWordsAreNotNames() {
        val word = listOf(Definition("suddenly", "adverb", emptyList()))
        val place = listOf(Definition("Paris", "noun", emptyList()))
        fun met(count: Int, uncased: Int) = Mentions(null, emptyList(), count.toUInt(), uncased.toUInt())
        assertEquals(true, isName(met(12, 0), emptyList()))
        assertEquals(true, isName(met(12, 2), word))
        // Mostly in small letters: an ordinary word at the start of a sentence.
        assertEquals(false, isName(met(3, 40), emptyList()))
        // Met for the first time: the dictionary decides.
        assertEquals(false, isName(met(0, 0), word))
        assertEquals(true, isName(met(0, 0), place))
        assertEquals(true, isName(met(1, 0), emptyList()))
    }
}
