package io.github.daryl_st.recto.data

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class LookupTest {
    private val lookup = Lookup(InstrumentationRegistry.getInstrumentation().targetContext)

    @Test
    fun findsWordsInTheAppItself() = runBlocking {
        assertEquals("go", lookup.find(" went ").first().word)
        assertEquals("", lookup.find("although").first().part)
        assertEquals("Dickens", lookup.find("Dickens").first().word)
        assertTrue(lookup.find("in spite of").size < 2)
        for (text in listOf("", "  ", "qqqq", "one two three four five", "x".repeat(500))) assertTrue(lookup.find(text).isEmpty())
        assertTrue(lookup.license().contains("Princeton"))
    }

    @Test
    fun suitsOnlyEnglishBooks() {
        for (language in listOf(null, "", "en", "en-GB", "EN", "und")) assertTrue(Lookup.suits(language))
        for (language in listOf("fr", "de-AT", "ja")) assertFalse(Lookup.suits(language))
    }
}
