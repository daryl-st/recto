package com.ryuk.recto.speech

import androidx.test.ext.junit.runners.AndroidJUnit4
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class SentencesTest {
    private fun split(text: String, start: Int = 0) = sentences(0, listOf(Passage(start, text)), Locale.ENGLISH)

    @Test
    fun splitsAndKeepsPlaces() {
        val text = "It was late.  “Who is there?” she asked. Nobody answered!"
        val found = split(text, 100)
        assertEquals("It was late.", found.first().text)
        assertEquals("Nobody answered!", found.last().text)
        for (sentence in found) assertEquals(sentence.text, text.substring(sentence.start - 100, sentence.end - 100))
    }

    @Test
    fun titlesAndInitialsDoNotEndASentence() {
        assertEquals(
            listOf("Mr. Holmes met Dr. Watson.", "J. R. Smith left."),
            split("Mr. Holmes met Dr. Watson. J. R. Smith left.").map { it.text },
        )
    }

    @Test
    fun leavesOutWhatCannotBeSaid() = assertTrue(split("* * *\n\uFFFC — …").isEmpty())

    @Test
    fun joinsWordsDividedBetweenLines() {
        val text = "An exam-\nple of a\nPDF."
        val sentence = split(text).single()
        assertEquals("An example of a PDF.", sentence.text)
        assertEquals(0 to text.length, sentence.start to sentence.end)
    }

    @Test
    fun cutsEndlessSentences() {
        for (text in listOf("word ".repeat(2_000), "x".repeat(5_000))) {
            val found = split(text)
            assertTrue(found.size > 1 && found.all { it.text.length <= 1_500 })
            assertEquals(text.count { it != ' ' }, found.sumOf { sentence -> sentence.text.count { it != ' ' } })
        }
    }
}
