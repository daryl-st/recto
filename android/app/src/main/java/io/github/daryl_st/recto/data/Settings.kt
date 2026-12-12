package io.github.daryl_st.recto.data

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit

enum class ThemeChoice { Auto, Paper, Dusk, Night }

class Settings(context: Context) {
    private val store = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    var theme by mutableStateOf(
        ThemeChoice.entries.firstOrNull { it.name == store.getString("theme", null) } ?: ThemeChoice.Auto,
    )
        private set

    /** Body text size in sp. */
    var textSize by mutableIntStateOf(store.getInt("textSize", 18).coerceIn(TEXT_SIZES))
        private set

    fun chooseTheme(choice: ThemeChoice) {
        theme = choice
        store.edit { putString("theme", choice.name) }
    }

    fun chooseTextSize(size: Int) {
        textSize = size.coerceIn(TEXT_SIZES)
        store.edit { putInt("textSize", textSize) }
    }

    companion object {
        val TEXT_SIZES = 13..32
    }
}
