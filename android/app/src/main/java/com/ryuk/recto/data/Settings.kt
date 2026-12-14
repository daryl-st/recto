package com.ryuk.recto.data

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import com.ryuk.recto.layout.ReadingFont
import org.json.JSONException
import org.json.JSONObject

enum class ThemeChoice { Auto, Paper, Sepia, Dusk, Night }

/** How text looks and moves. The defaults should suit most people. */
data class ReadingStyle(
    /** Body text size in sp. */
    val textSize: Int = 18,
    val font: ReadingFont = ReadingFont.Classic,
    /** Steps from tight to loose, and from narrow to wide. */
    val spacing: Int = 2,
    val margins: Int = 1,
    val scroll: Boolean = false,
    /** Follow the book's alignment, indents and spacing. */
    val bookStyle: Boolean = true,
) {
    val lineSpacing get() = LINE_SPACING[spacing]
    val marginDp get() = MARGIN_DP[margins]

    companion object {
        val TEXT_SIZES = 13..32
        private val LINE_SPACING = floatArrayOf(1.18f, 1.3f, 1.42f, 1.56f, 1.72f)
        private val MARGIN_DP = intArrayOf(16, 26, 38, 52)
        val SPACINGS = LINE_SPACING.indices
        val MARGINS = MARGIN_DP.indices
    }
}

class Settings(context: Context) {
    private val store = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val defaults = ReadingStyle()

    var theme by mutableStateOf(savedTheme())
        private set

    var style by mutableStateOf(savedStyle())
        private set

    /** Fixed pages scroll instead of turning. Separate, as people read comics and novels differently. */
    var scrollsPages by mutableStateOf(store.getBoolean("scrollsPages", false))
        private set

    /** PDF pages take the colors of the theme. */
    var tintsPages by mutableStateOf(store.getBoolean("tintsPages", true))
        private set

    /** Of the voice that reads aloud. */
    var speed by mutableStateOf(store.getFloat("speed", 1f).coerceIn(0.5f, 3f))
        private set

    var volumeKeys by mutableStateOf(store.getBoolean("volumeKeys", false))
        private set

    /** Touching either side of a page goes forward; swiping still goes both ways. */
    var tapsForward by mutableStateOf(store.getBoolean("tapsForward", false))
        private set
    var edgeBrightness by mutableStateOf(store.getBoolean("edgeBrightness", false))
        private set

    /** While reading, from 0 to 1. Null follows the phone. Not part of a backup, as screens differ. */
    var brightness by mutableStateOf(store.getFloat("brightness", -1f).takeIf { it in 0f..1f })
        private set

    var sort by mutableStateOf(savedSort())
        private set

    fun choosePages(scroll: Boolean = scrollsPages, tint: Boolean = tintsPages) {
        scrollsPages = scroll
        tintsPages = tint
        store.edit {
            putBoolean("scrollsPages", scroll)
            putBoolean("tintsPages", tint)
        }
    }

    fun chooseSpeed(value: Float) {
        speed = value
        store.edit { putFloat("speed", value) }
    }

    fun chooseControls(volumeKeys: Boolean = this.volumeKeys, tapsForward: Boolean = this.tapsForward, edgeBrightness: Boolean = this.edgeBrightness) {
        this.volumeKeys = volumeKeys
        this.tapsForward = tapsForward
        this.edgeBrightness = edgeBrightness
        if (!edgeBrightness) dim(null)
        store.edit {
            putBoolean("volumeKeys", volumeKeys)
            putBoolean("tapsForward", tapsForward)
            putBoolean("edgeBrightness", edgeBrightness)
        }
    }

    /** Saved only when [isFinal], as it changes with every move of the finger. */
    fun dim(level: Float?, isFinal: Boolean = true) {
        brightness = level
        if (isFinal) store.edit { putFloat("brightness", level ?: -1f) }
    }

    /** What was chosen for a comic, as many do not say that they are read from right to left. */
    fun isRightToLeft(fingerprint: String, default: Boolean) = store.getBoolean("rightToLeft $fingerprint", default)

    fun chooseDirection(fingerprint: String, rightToLeft: Boolean) = store.edit { putBoolean("rightToLeft $fingerprint", rightToLeft) }

    fun choose(sort: Sort) {
        this.sort = sort
        store.edit { putString("sort", sort.name) }
    }

    fun choose(theme: ThemeChoice) {
        this.theme = theme
        store.edit { putString("theme", theme.name) }
    }

    fun choose(style: ReadingStyle) {
        val safe = style.copy(
            textSize = style.textSize.coerceIn(ReadingStyle.TEXT_SIZES),
            spacing = style.spacing.coerceIn(ReadingStyle.SPACINGS),
            margins = style.margins.coerceIn(ReadingStyle.MARGINS),
        )
        this.style = safe
        store.edit {
            putInt("textSize", safe.textSize)
            putString("font", safe.font.name)
            putInt("spacing", safe.spacing)
            putInt("margins", safe.margins)
            putBoolean("scroll", safe.scroll)
            putBoolean("bookStyle", safe.bookStyle)
        }
    }

    /** Everything chosen so far, for a backup. */
    fun export(): String = JSONObject(store.all).toString()

    /** Takes over the settings of a backup, as far as they make sense. */
    fun restore(json: String) {
        val saved = try {
            JSONObject(json)
        } catch (_: JSONException) {
            return
        }
        store.edit {
            for (key in saved.keys()) {
                val value = saved.get(key)
                when {
                    key in WORDS && value is String -> putString(key, value)
                    key in NUMBERS && value is Int -> putInt(key, value)
                    (key in SWITCHES || key.startsWith("rightToLeft ")) && value is Boolean -> putBoolean(key, value)
                }
            }
        }
        theme = savedTheme()
        style = savedStyle()
        sort = savedSort()
        scrollsPages = store.getBoolean("scrollsPages", false)
        tintsPages = store.getBoolean("tintsPages", true)
        volumeKeys = store.getBoolean("volumeKeys", false)
        tapsForward = store.getBoolean("tapsForward", false)
        edgeBrightness = store.getBoolean("edgeBrightness", false)
    }

    private fun savedTheme() = named(store.getString("theme", null), ThemeChoice.Auto)

    private fun savedSort() = named(store.getString("sort", null), Sort.Recent)

    private fun savedStyle() = ReadingStyle(
        store.getInt("textSize", defaults.textSize).coerceIn(ReadingStyle.TEXT_SIZES),
        named(store.getString("font", null), defaults.font),
        store.getInt("spacing", defaults.spacing).coerceIn(ReadingStyle.SPACINGS),
        store.getInt("margins", defaults.margins).coerceIn(ReadingStyle.MARGINS),
        store.getBoolean("scroll", defaults.scroll),
        store.getBoolean("bookStyle", defaults.bookStyle),
    )

    private companion object {
        val WORDS = setOf("theme", "font", "sort")
        val NUMBERS = setOf("textSize", "spacing", "margins")
        val SWITCHES = setOf("scroll", "bookStyle", "scrollsPages", "tintsPages", "volumeKeys", "tapsForward", "edgeBrightness")
    }

    private inline fun <reified T : Enum<T>> named(name: String?, default: T) =
        enumValues<T>().firstOrNull { it.name == name } ?: default
}
