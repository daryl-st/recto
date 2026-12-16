package com.ryuk.recto.data

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import com.ryuk.recto.layout.BundledFont
import com.ryuk.recto.layout.OwnFont
import com.ryuk.recto.layout.ReadingFont
import java.io.File
import org.json.JSONException
import org.json.JSONObject

enum class ThemeChoice { Auto, Paper, Sepia, Linen, Sage, Rose, Mist, Dusk, Cocoa, Forest, Slate, Ember, Night }

/** How text looks and moves. The defaults should suit most people. */
data class ReadingStyle(
    /** Body text size in sp. */
    val textSize: Int = 18,
    val font: ReadingFont = BundledFont.Classic,
    /** Steps from tight to loose, and from narrow to wide. */
    val spacing: Int = 2,
    val margins: Int = 1,
    val scroll: Boolean = false,
    /** Follow the book's alignment, indents and spacing. */
    val bookStyle: Boolean = true,
    /** Even right edges, with words divided where needed. Off gives a ragged edge. */
    val justify: Boolean = true,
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

    val fonts = OwnFonts(File(context.filesDir, "fonts"))
    private var general by mutableStateOf(savedStyle())

    /** The style of the open book, if it has its own. */
    private var own by mutableStateOf<ReadingStyle?>(null)
    private var saveOwn: (String) -> Unit = {}
    val hasOwnStyle get() = own != null

    /** How to show the open book. */
    val style get() = own ?: general

    /** Fixed pages scroll instead of turning. Separate, as people read comics and novels differently. */
    var scrollsPages by mutableStateOf(store.getBoolean("scrollsPages", false))
        private set

    /** PDF pages take the colors of the theme. */
    var tintsPages by mutableStateOf(store.getBoolean("tintsPages", true))
        private set

    /** White edges of PDF pages are cut off when turning pages. */
    var cropsPages by mutableStateOf(store.getBoolean("cropsPages", false))
        private set

    /** Of the voice that reads aloud. */
    var speed by mutableStateOf(savedSpeed())
        private set

    /** One of [com.ryuk.recto.ui.AutoScroll.SPEEDS]. */
    var scrollSpeed by mutableStateOf(savedScrollSpeed())
        private set

    /** "portrait" or "landscape" while reading, or null to follow the phone. */
    var orientation by mutableStateOf(savedOrientation())
        private set

    var volumeKeys by mutableStateOf(store.getBoolean("volumeKeys", false))
        private set

    /** Reading goals; each one that is 0 is not set. */
    var goals by mutableStateOf(savedGoals())
        private set

    fun chooseGoals(value: Goals) {
        goals = value
        store.edit {
            putInt("goalDayMinutes", value.dayMinutes)
            putInt("goalWeekMinutes", value.weekMinutes)
            putInt("goalMonthBooks", value.monthBooks)
            putInt("goalYearBooks", value.yearBooks)
        }
    }

    /** Touching either side of a page goes forward; swiping still goes both ways. */
    var tapsForward by mutableStateOf(store.getBoolean("tapsForward", false))
        private set
    var edgeBrightness by mutableStateOf(store.getBoolean("edgeBrightness", false))
        private set

    /** While reading, from 0 to 1. Null follows the phone. Not part of a backup, as screens differ. */
    var brightness by mutableStateOf(store.getFloat("brightness", -1f).takeIf { it in 0f..1f })
        private set

    /** Darker than the phone can go: how much of the page is covered in black, up to [MOST_SHADE]. */
    var shade by mutableStateOf(store.getFloat("shade", 0f).coerceIn(0f, MOST_SHADE))
        private set

    /** How much blue light is taken out while reading, from 0 for none to 1. */
    var warmth by mutableStateOf(store.getFloat("warmth", 0f).coerceIn(0f, 1f))
        private set

    /** Minutes the screen stays on after the last touch while reading; 0 follows the phone, -1 is always. */
    var screenOn by mutableStateOf(savedScreenOn())
        private set

    fun chooseWarmth(value: Float, isFinal: Boolean = true) {
        warmth = value.coerceIn(0f, 1f)
        if (isFinal) store.edit { putFloat("warmth", warmth) }
    }

    fun chooseScreenOn(minutes: Int) {
        screenOn = minutes
        store.edit { putInt("screenOn", minutes) }
    }

    var sort by mutableStateOf(savedSort())
        private set

    /** Uses the style that was saved for a book, and gives changes to [save]. Empty if it has none. */
    fun enter(saved: String, save: (String) -> Unit) {
        own = if (saved.isEmpty()) null else styleFrom(saved)
        saveOwn = save
    }

    fun leave() {
        own = null
        saveOwn = {}
    }

    /** Whether the open book keeps its style for itself. */
    fun separate(isOwn: Boolean) {
        if (isOwn == hasOwnStyle) return
        own = if (isOwn) general else null
        saveOwn(own?.write().orEmpty())
    }

    /** Takes a font away. Books that used it go back to the usual one. */
    fun remove(font: OwnFont) {
        val next = style.copy(font = defaults.font)
        if (style.font == font) choose(next)
        if (general.font == font) saveGeneral(general.copy(font = defaults.font))
        fonts.remove(font)
    }

    fun choosePages(scroll: Boolean = scrollsPages, tint: Boolean = tintsPages, crop: Boolean = cropsPages) {
        scrollsPages = scroll
        tintsPages = tint
        cropsPages = crop
        store.edit {
            putBoolean("scrollsPages", scroll)
            putBoolean("tintsPages", tint)
            putBoolean("cropsPages", crop)
        }
    }

    fun chooseSpeed(value: Float) {
        speed = value
        store.edit { putFloat("speed", value) }
    }

    fun chooseScrollSpeed(value: Int) {
        scrollSpeed = value
        store.edit { putInt("scrollSpeed", value) }
    }

    fun chooseOrientation(value: String?) {
        orientation = value
        store.edit { putString("orientation", value) }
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

    /**
     * Saved only when [isFinal], as it changes with every move of the finger.
     * [shade] goes on below the darkest the phone can do.
     */
    fun dim(level: Float?, shade: Float = 0f, isFinal: Boolean = true) {
        brightness = level
        this.shade = if (level == null) 0f else shade.coerceIn(0f, MOST_SHADE)
        if (isFinal) store.edit {
            putFloat("brightness", level ?: -1f)
            putFloat("shade", this@Settings.shade)
        }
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
        if (own == null) return saveGeneral(safe)
        own = safe
        saveOwn(safe.write())
    }

    private fun saveGeneral(style: ReadingStyle) {
        general = style
        store.edit {
            putInt("textSize", style.textSize)
            putString("font", style.font.key)
            putInt("spacing", style.spacing)
            putInt("margins", style.margins)
            putBoolean("scroll", style.scroll)
            putBoolean("bookStyle", style.bookStyle)
            putBoolean("justify", style.justify)
        }
    }

    private fun ReadingStyle.write(): String = JSONObject()
        .put("textSize", textSize).put("font", font.key).put("spacing", spacing).put("margins", margins).put("scroll", scroll).put("bookStyle", bookStyle).put("justify", justify)
        .toString()

    /** Null if it makes no sense. What is missing is as usual. */
    private fun styleFrom(json: String): ReadingStyle? {
        val saved = try {
            JSONObject(json)
        } catch (_: JSONException) {
            return null
        }
        return ReadingStyle(
            saved.optInt("textSize", general.textSize).coerceIn(ReadingStyle.TEXT_SIZES),
            font(saved.optString("font")),
            saved.optInt("spacing", general.spacing).coerceIn(ReadingStyle.SPACINGS),
            saved.optInt("margins", general.margins).coerceIn(ReadingStyle.MARGINS),
            saved.optBoolean("scroll", general.scroll),
            saved.optBoolean("bookStyle", general.bookStyle),
            saved.optBoolean("justify", general.justify),
        )
    }

    /** A font that is gone is replaced by the usual one. */
    private fun font(key: String?): ReadingFont =
        BundledFont.entries.firstOrNull { it.key == key } ?: fonts.all.firstOrNull { it.key == key } ?: defaults.font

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
                    key in FRACTIONS && value is Number -> putFloat(key, value.toFloat())
                    (key in SWITCHES || key.startsWith("rightToLeft ")) && value is Boolean -> putBoolean(key, value)
                }
            }
        }
        theme = savedTheme()
        general = savedStyle()
        sort = savedSort()
        speed = savedSpeed()
        orientation = savedOrientation()
        scrollSpeed = savedScrollSpeed()
        scrollsPages = store.getBoolean("scrollsPages", false)
        tintsPages = store.getBoolean("tintsPages", true)
        cropsPages = store.getBoolean("cropsPages", false)
        volumeKeys = store.getBoolean("volumeKeys", false)
        tapsForward = store.getBoolean("tapsForward", false)
        edgeBrightness = store.getBoolean("edgeBrightness", false)
        goals = savedGoals()
        warmth = store.getFloat("warmth", 0f).coerceIn(0f, 1f)
        screenOn = savedScreenOn()
    }

    private fun savedScreenOn() = store.getInt("screenOn", 0).takeIf { it in SCREEN_ON } ?: 0

    private fun savedGoals() = Goals(
        store.getInt("goalDayMinutes", 0).coerceIn(0, 24 * 60),
        store.getInt("goalWeekMinutes", 0).coerceIn(0, 7 * 24 * 60),
        store.getInt("goalMonthBooks", 0).coerceIn(0, 1_000),
        store.getInt("goalYearBooks", 0).coerceIn(0, 10_000),
    )

    private fun savedOrientation() = store.getString("orientation", null)?.takeIf { it == "portrait" || it == "landscape" }

    private fun savedSpeed() = store.getFloat("speed", 1f).coerceIn(0.5f, 3f)

    private fun savedScrollSpeed() = store.getInt("scrollSpeed", 4).coerceIn(1, 12)

    private fun savedTheme() = named(store.getString("theme", null), ThemeChoice.Auto)

    private fun savedSort() = named(store.getString("sort", null), Sort.Recent)

    private fun savedStyle() = ReadingStyle(
        store.getInt("textSize", defaults.textSize).coerceIn(ReadingStyle.TEXT_SIZES),
        font(store.getString("font", null)),
        store.getInt("spacing", defaults.spacing).coerceIn(ReadingStyle.SPACINGS),
        store.getInt("margins", defaults.margins).coerceIn(ReadingStyle.MARGINS),
        store.getBoolean("scroll", defaults.scroll),
        store.getBoolean("bookStyle", defaults.bookStyle),
        store.getBoolean("justify", defaults.justify),
    )

    private companion object {
        val WORDS = setOf("theme", "font", "sort", "orientation")
        val NUMBERS = setOf("textSize", "spacing", "margins", "scrollSpeed", "goalDayMinutes", "goalWeekMinutes", "goalMonthBooks", "goalYearBooks", "screenOn")
        val FRACTIONS = setOf("speed", "warmth")
        val SWITCHES = setOf("scroll", "bookStyle", "justify", "scrollsPages", "tintsPages", "cropsPages", "volumeKeys", "tapsForward", "edgeBrightness")
    }

    private inline fun <reified T : Enum<T>> named(name: String?, default: T) =
        enumValues<T>().firstOrNull { it.name == name } ?: default
}

const val MOST_SHADE = 0.8f

/** Choices for how long the screen stays on: as the phone, minutes, or always. */
val SCREEN_ON = listOf(0, 5, 15, 30, -1)

/** How much someone wants to read. Each goal that is 0 is not shown. */
data class Goals(val dayMinutes: Int = 0, val weekMinutes: Int = 0, val monthBooks: Int = 0, val yearBooks: Int = 0) {
    val isEmpty get() = dayMinutes == 0 && weekMinutes == 0 && monthBooks == 0 && yearBooks == 0
}
