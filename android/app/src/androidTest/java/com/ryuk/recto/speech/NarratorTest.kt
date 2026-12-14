package com.ryuk.recto.speech

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.ryuk.recto.core.Annotation
import com.ryuk.recto.core.BookInfo
import com.ryuk.recto.core.Position
import com.ryuk.recto.core.TocEntry
import com.ryuk.recto.layout.Link
import com.ryuk.recto.layout.Stretch
import com.ryuk.recto.ui.OpenBook
import com.ryuk.recto.ui.Place
import java.util.Locale
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class NarratorTest {
    private class FakeVoice : Voice {
        override var listener: Voice.Listener? = null
        val queue = ArrayList<Pair<String, String>>()
        override fun say(text: String, id: String) {
            queue += id to text
        }

        override fun hush() = queue.clear()
    }

    private class Range(override val chapter: Int, override val start: Int, override val end: Int) : Stretch

    /** Pages of 20 characters; every sentence has 10 with the space after it. */
    private class FakeReader(vararg val chapters: String) : OpenBook {
        override val info = BookInfo("T", emptyList(), "en", null, null, emptyList(), chapters.map { 100uL }, null)
        override var here by mutableStateOf<Stretch?>(Range(0, 0, 20))
        override var jumps by mutableIntStateOf(0)
        override val isPaged = true
        override val hasText = true
        override val origin = null
        override val isAway = false
        override val failed = false
        override val position get() = Position(here!!.chapter.toUInt(), here!!.start.toUInt(), "", 2u)
        override val readingFrom get() = Place(here!!.chapter, here!!.start)
        fun show(chapter: Int, offset: Int) {
            here = Range(chapter, offset / 20 * 20, offset / 20 * 20 + 20)
        }

        override fun shows(chapter: Int, from: Int, to: Int) = here!!.let { it.chapter == chapter && from < it.end && to > it.start }
        override suspend fun prose(chapter: Int) = listOf(Passage(0, chapters[chapter]))
        override fun readOn(place: Place, slide: () -> Boolean) {
            if (!slide()) show(place.chapter, place.offset)
        }

        override fun open(entry: TocEntry) = Unit
        override fun follow(link: Link) = Unit
        override fun goTo(place: Place) = Unit
        override fun goBack() = Unit
        override fun seek(fraction: Float) = Unit
        override fun progress() = 0f
        override fun label(position: Position) = ""
        override fun label(progress: Float) = ""
        override fun title() = ""
        override fun chapterTitle(chapter: Int) = ""
        override fun text(chapter: Int, from: Int, to: Int) = ""
        override fun annotate(book: Long, chapter: Int, from: Int, to: Int): Annotation = throw UnsupportedOperationException()
        override fun close() = Unit
    }

    private val voice = FakeVoice()
    private var ended: Boolean? = null
    private var slides = 0
    private val first = "Aaaa aaa. Bbbb bbb. Cccc ccc. Dddd ddd. Eeee eee. "

    private fun TestScope.narrator(reader: FakeReader, slide: () -> Boolean = { false }) =
        Narrator(backgroundScope, voice, slide) { ended = it }.also {
            it.start(reader, Locale.ENGLISH)
            settle()
        }

    private fun TestScope.settle() {
        Snapshot.sendApplyNotifications()
        testScheduler.runCurrent()
    }

    private fun TestScope.sayOne(): String {
        val (id, text) = voice.queue.first()
        voice.listener!!.onStart(id)
        settle()
        // Moving the page may have given the voice something else to say.
        if (voice.queue.firstOrNull()?.first == id) voice.queue.removeAt(0)
        voice.listener!!.onDone(id)
        settle()
        return text
    }

    @Test
    fun readsToTheEndAndTurnsThePages() = runTest {
        val reader = FakeReader(first, "* * *", "Ffff fff.")
        val narrator = narrator(reader)
        assertEquals(3, voice.queue.size)
        val said = ArrayList<String>()
        val pages = ArrayList<Int>()
        while (narrator.isActive) {
            said += sayOne()
            pages += reader.here!!.start
            testScheduler.advanceTimeBy(2_000)
            settle()
        }
        assertEquals(listOf("Aaaa aaa.", "Bbbb bbb.", "Cccc ccc.", "Dddd ddd.", "Eeee eee.", "Ffff fff."), said)
        assertEquals(listOf(0, 0, 20, 20, 40, 0), pages)
        assertEquals(2, reader.here!!.chapter)
        assertEquals(false, ended)
    }

    @Test
    fun turningThePageTakesTheVoiceAlong() = runTest {
        val reader = FakeReader(first)
        val narrator = narrator(reader)
        sayOne()
        reader.show(0, 40)
        settle()
        assertEquals("Eeee eee.", voice.queue.first().second)
        assertTrue(narrator.isPlaying)
    }

    @Test
    fun pausingGoesOnWithTheSameSentence() = runTest {
        val narrator = narrator(FakeReader(first))
        sayOne()
        voice.listener!!.onStart(voice.queue.first().first)
        val old = voice.queue.first().first
        narrator.pause()
        settle()
        assertTrue(voice.queue.isEmpty() && narrator.isActive && !narrator.isPlaying)
        // A late report about what was stopped changes nothing.
        voice.listener!!.onDone(old)
        narrator.resume()
        settle()
        assertEquals("Bbbb bbb.", voice.queue.first().second)
    }

    @Test
    fun asksAgainForAPageThatDidNotTurn() = runTest {
        val narrator = narrator(FakeReader(first)) { slides++; true }
        repeat(2) { sayOne() }
        val id = voice.queue.first().first
        voice.listener!!.onStart(id)
        voice.listener!!.onProgress(id, 2)
        assertEquals(1, slides)
        testScheduler.advanceTimeBy(1_500)
        settle()
        voice.listener!!.onProgress(id, 5)
        assertEquals(2, slides)
        narrator.stop()
        assertNull(narrator.spoken)
    }

    @Test
    fun givesUpWhenTheVoiceFails() = runTest {
        val narrator = narrator(FakeReader(first))
        repeat(3) {
            voice.listener!!.onFailed(voice.queue.removeAt(0).first)
            settle()
        }
        assertFalse(narrator.isActive)
        assertEquals(true, ended)
    }

    @Test
    fun saysSoWhenThereIsNothingToRead() = runTest {
        narrator(FakeReader("* * *"))
        advanceUntilIdle()
        assertEquals(true, ended)
    }
}
