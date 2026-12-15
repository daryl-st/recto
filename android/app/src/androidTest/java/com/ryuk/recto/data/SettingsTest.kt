package com.ryuk.recto.data

import android.content.Context
import android.content.ContextWrapper
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.ryuk.recto.core.BookException
import com.ryuk.recto.layout.BundledFont
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class SettingsTest {
    private val app = InstrumentationRegistry.getInstrumentation().targetContext
    private val folder = File(app.cacheDir, "settings test")

    /** Nothing here may touch what the app itself has saved. */
    private val context = object : ContextWrapper(app) {
        override fun getFilesDir() = folder
        override fun getSharedPreferences(name: String, mode: Int) = app.getSharedPreferences("test $name", Context.MODE_PRIVATE)
    }

    @Before
    @After
    fun clean() {
        folder.deleteRecursively()
        app.deleteSharedPreferences("test settings")
    }

    private fun font(name: String) = app.assets.open("fonts/$name.ttf").use { it.readBytes() }

    @Test
    fun aBookKeepsItsOwnStyle() {
        val settings = Settings(context)
        var saved = ""
        settings.choose(settings.style.copy(textSize = 20))
        settings.enter("") { saved = it }
        assertFalse(settings.hasOwnStyle)
        settings.separate(true)
        settings.choose(settings.style.copy(textSize = 30, font = BundledFont.Atkinson, scroll = true))
        settings.leave()
        assertEquals(20, settings.style.textSize)
        assertEquals(20, Settings(context).style.textSize)

        settings.enter(saved) { saved = it }
        assertEquals(ReadingStyle(textSize = 30, font = BundledFont.Atkinson, scroll = true), settings.style)
        settings.separate(false)
        assertEquals("", saved)
        assertEquals(20, settings.style.textSize)
    }

    @Test
    fun oddStylesDoNoHarm() {
        val settings = Settings(context)
        settings.enter("not json") {}
        assertFalse(settings.hasOwnStyle)
        settings.enter("""{"textSize":900,"font":"own Gone","spacing":-4,"margins":"x"}""") {}
        assertEquals(ReadingStyle.TEXT_SIZES.last, settings.style.textSize)
        assertEquals(BundledFont.Classic, settings.style.font)
        assertEquals(0, settings.style.spacing)
    }

    @Test
    fun ownFontsAreKeptAndRemoved() {
        OwnFonts(File(folder, "fonts")).apply {
            save(font("literata"))
            save(font("literata-italic"))
        }
        val settings = Settings(context)
        val font = settings.fonts.all.single()
        assertEquals(listOf(false, true), font.faces.map { it.isItalic }.sorted())
        font.build()
        settings.choose(settings.style.copy(font = font))
        assertEquals(font, Settings(context).style.font)
        settings.remove(font)
        assertEquals(BundledFont.Classic, settings.style.font)
        assertTrue(Settings(context).fonts.all.isEmpty())
    }

    @Test(expected = BookException.Unsupported::class)
    fun otherFilesAreNotFonts() {
        OwnFonts(File(folder, "fonts")).save("no font".toByteArray())
    }

    @Test
    fun aBackupBringsTheSpeeds() {
        Settings(context).apply {
            chooseSpeed(1.4f)
            chooseScrollSpeed(7)
            chooseOrientation("landscape")
            choose(style.copy(justify = false))
        }
        val saved = Settings(context).export()
        clean()
        val settings = Settings(context)
        settings.restore(saved)
        assertEquals(1.4f, settings.speed, 0.001f)
        assertEquals(7, settings.scrollSpeed)
        assertEquals("landscape", settings.orientation)
        assertFalse(settings.style.justify)
    }
}
