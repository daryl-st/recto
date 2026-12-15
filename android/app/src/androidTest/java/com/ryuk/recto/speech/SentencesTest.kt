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

    @Test
    fun leavesOutRunningHeadsAndPageNumbers() {
        val page = "HOW TO INTEGRATE 191\nThis process is called integrating.\nIt is the reverse.\n191"
        val nearby = mapOf(-2 to "HOW TO INTEGRATE 189\nSome text.", -1 to "CALCULUS MADE EASY 190\nMore.\n190", 1 to "CALCULUS MADE EASY 192\nAnd more.")
        val body = bodyOf(page, nearby)
        assertEquals("This process is called integrating.\nIt is the reverse.", page.substring(body))
    }

    @Test
    fun leavesOutRunningHeadsThatNameTheSection() {
        // Odd pages carry the section's name, which changes every few pages.
        val page = "SOME OTHER INTEGRALS 199\n(for if y = x).\nAlso this."
        val nearby = mapOf(-2 to "EASIEST INTEGRATIONS 197\nText.", -1 to "CALCULUS MADE EASY 198\nText.", 2 to "DOUBLE INTEGRALS 201\nText.")
        assertEquals("(for if y = x).\nAlso this.", page.substring(bodyOf(page, nearby)))
    }

    @Test
    fun keepsFirstLinesThatAreNotRunningHeads() {
        // The first page of a chapter, and lines that only look alike.
        val page = "Chapter One\nIt began here."
        assertEquals(page, page.substring(bodyOf(page, mapOf(-1 to "CALCULUS MADE EASY 4\nText.", 1 to "Chapter Two\nText."))))
        val sentence = "The end is near.\nThen it came."
        assertEquals(sentence, sentence.substring(bodyOf(sentence, mapOf(1 to "The end is near.\nOther."))))
        val numbered = "In 1914 the war began\nand went on."
        assertEquals(numbered, numbered.substring(bodyOf(numbered, mapOf(2 to "By 1915 it was\neverywhere."))))
        assertEquals("one line", "one line".substring(bodyOf("one line", emptyMap())))
    }

    @Test
    fun splitsSentencesThatEndInALetterAfterASign() =
        assertEquals(2, split("Then y = x + C. Also we may deduce the following.").size)
}
