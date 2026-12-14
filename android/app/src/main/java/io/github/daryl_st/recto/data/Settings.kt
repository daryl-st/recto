package io.github.daryl_st.recto.data

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import io.github.daryl_st.recto.layout.ReadingFont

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

    var theme by mutableStateOf(named(store.getString("theme", null), ThemeChoice.Auto))
        private set

    var style by mutableStateOf(
        ReadingStyle(
            store.getInt("textSize", defaults.textSize).coerceIn(ReadingStyle.TEXT_SIZES),
            named(store.getString("font", null), defaults.font),
            store.getInt("spacing", defaults.spacing).coerceIn(ReadingStyle.SPACINGS),
            store.getInt("margins", defaults.margins).coerceIn(ReadingStyle.MARGINS),
            store.getBoolean("scroll", defaults.scroll),
            store.getBoolean("bookStyle", defaults.bookStyle),
        ),
    )
        private set

    /** Fixed pages scroll instead of turning. Separate, as people read comics and novels differently. */
    var scrollsPages by mutableStateOf(store.getBoolean("scrollsPages", false))
        private set

    /** PDF pages take the colors of the theme. */
    var tintsPages by mutableStateOf(store.getBoolean("tintsPages", true))
        private set

    var sort by mutableStateOf(named(store.getString("sort", null), Sort.Recent))
        private set

    fun choosePages(scroll: Boolean = scrollsPages, tint: Boolean = tintsPages) {
        scrollsPages = scroll
        tintsPages = tint
        store.edit {
            putBoolean("scrollsPages", scroll)
            putBoolean("tintsPages", tint)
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

    private inline fun <reified T : Enum<T>> named(name: String?, default: T) =
        enumValues<T>().firstOrNull { it.name == name } ?: default
}
