package com.ryuk.recto.layout

import android.content.res.AssetManager
import android.graphics.Typeface
import android.graphics.fonts.Font
import android.graphics.fonts.FontFamily
import android.graphics.fonts.FontStyle
import android.util.Log
import java.io.File
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap

/** A font for reading, with its bold and italic. */
sealed interface ReadingFont {
    /** For saving a choice. */
    val key: String
    val label: String

    /** Fonts fall back to the system's for scripts they lack. */
    fun load(assets: AssetManager): Typeface
}

enum class BundledFont : ReadingFont {
    Classic, Literata, Atkinson, Sans;

    override val key get() = name
    override val label get() = name

    override fun load(assets: AssetManager): Typeface = when (this) {
        Classic -> Typeface.SERIF
        Sans -> Typeface.SANS_SERIF
        Literata -> bundled(assets, "literata", "serif")
        Atkinson -> bundled(assets, "atkinson", "sans-serif")
    }

    private fun bundled(assets: AssetManager, name: String, fallback: String): Typeface = LOADED.getOrPut(this) {
        fun font(file: String, weight: Int, slant: Int) =
            Font.Builder(assets, "fonts/$file.ttf").setFontVariationSettings("'wght' $weight").setWeight(weight).setSlant(slant).build()
        val family = FontFamily.Builder(font(name, 400, FontStyle.FONT_SLANT_UPRIGHT))
            .addFont(font(name, 700, FontStyle.FONT_SLANT_UPRIGHT))
            .addFont(font("$name-italic", 400, FontStyle.FONT_SLANT_ITALIC))
            .addFont(font("$name-italic", 700, FontStyle.FONT_SLANT_ITALIC))
            .build()
        Typeface.CustomFallbackBuilder(family).setSystemFallback(fallback).build()
    }
}

/** One file of a family. A variable one has every weight in it. */
data class Face(val file: File, val weight: Int, val isItalic: Boolean, val isVariable: Boolean)

/** A font that the reader added. Bold and italic are imitated if there is no file for them. */
data class OwnFont(override val label: String, val faces: List<Face>) : ReadingFont {
    override val key get() = KEY + label

    override fun load(assets: AssetManager): Typeface = LOADED.getOrPut(this) {
        try {
            build()
        } catch (e: IOException) {
            Log.w("Recto", "cannot load $label", e)
            Typeface.SERIF
        }
    }

    /** Throws if the files cannot be used. */
    fun build(): Typeface {
        val fonts = LinkedHashMap<Pair<Int, Boolean>, Font>()
        // Files made for one weight are better than a variable one.
        for (face in faces.sortedBy { it.isVariable }) {
            for (weight in if (face.isVariable) listOf(400, 700) else listOf(face.weight)) {
                if (weight to face.isItalic in fonts) continue
                val font = Font.Builder(face.file).setWeight(weight)
                    .setSlant(if (face.isItalic) FontStyle.FONT_SLANT_ITALIC else FontStyle.FONT_SLANT_UPRIGHT)
                if (face.isVariable) font.setFontVariationSettings("'wght' $weight")
                fonts[weight to face.isItalic] = font.build()
            }
        }
        val all = fonts.values.toList()
        val family = FontFamily.Builder(all.firstOrNull() ?: throw IOException("no files"))
        all.drop(1).forEach(family::addFont)
        return Typeface.CustomFallbackBuilder(family.build()).setSystemFallback("serif").build()
    }

    companion object {
        const val KEY = "own "
    }
}

private val LOADED = ConcurrentHashMap<ReadingFont, Typeface>()
