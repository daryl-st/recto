package io.github.daryl_st.recto.layout

import android.content.res.AssetManager
import android.graphics.Typeface
import android.graphics.fonts.Font
import android.graphics.fonts.FontFamily
import android.graphics.fonts.FontStyle

enum class ReadingFont(val label: String) {
    Classic("Classic"),
    Literata("Literata"),
    Atkinson("Atkinson"),
    Sans("Sans"),
    ;

    /** Bundled faces fall back to the system's for scripts they lack. */
    fun load(assets: AssetManager): Typeface = when (this) {
        Classic -> Typeface.SERIF
        Sans -> Typeface.SANS_SERIF
        Literata -> bundled(assets, "literata", "serif")
        Atkinson -> bundled(assets, "atkinson", "sans-serif")
    }

    private fun bundled(assets: AssetManager, name: String, fallback: String): Typeface = loaded.getOrPut(this) {
        fun font(file: String, weight: Int, slant: Int) =
            Font.Builder(assets, "fonts/$file.ttf").setFontVariationSettings("'wght' $weight").setWeight(weight).setSlant(slant).build()
        val family = FontFamily.Builder(font(name, 400, FontStyle.FONT_SLANT_UPRIGHT))
            .addFont(font(name, 700, FontStyle.FONT_SLANT_UPRIGHT))
            .addFont(font("$name-italic", 400, FontStyle.FONT_SLANT_ITALIC))
            .addFont(font("$name-italic", 700, FontStyle.FONT_SLANT_ITALIC))
            .build()
        Typeface.CustomFallbackBuilder(family).setSystemFallback(fallback).build()
    }

    private companion object {
        val loaded = java.util.concurrent.ConcurrentHashMap<ReadingFont, Typeface>()
    }
}
