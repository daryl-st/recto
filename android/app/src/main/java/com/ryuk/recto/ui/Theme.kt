package com.ryuk.recto.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import com.ryuk.recto.data.ThemeChoice

@Immutable
data class Palette(
    val paper: Color,
    /** Raised surfaces: bars, sheets, buttons. */
    val surface: Color,
    val ink: Color,
    val muted: Color,
    val line: Color,
    val accent: Color,
    val onAccent: Color,
    val isDark: Boolean,
    /** Highlighter colors as they look on buttons. On the page they are see-through. */
    val markers: List<Color> = listOf(Color(0xFFE5B04A), Color(0xFFD97E6A), Color(0xFF93AC6B), Color(0xFF7FA3B8)),
)

val MARKER_NAMES = listOf("Yellow", "Red", "Green", "Blue")

/** Warm cream with brown-black ink and terracotta. */
val Paper = Palette(
    paper = Color(0xFFFAF5EC), surface = Color(0xFFF3EBDD), ink = Color(0xFF2B2420), muted = Color(0xFF766858),
    line = Color(0xFFE2D7C5), accent = Color(0xFFA8492A), onAccent = Color(0xFFFFF9F0), isDark = false,
)

/** Aged paper, for bright rooms where cream is still too white. */
val Sepia = Palette(
    paper = Color(0xFFEFE0C4), surface = Color(0xFFE7D6B6), ink = Color(0xFF3B2A1C), muted = Color(0xFF6E573E),
    line = Color(0xFFD3BE99), accent = Color(0xFF94401F), onAccent = Color(0xFFFFF5E6), isDark = false,
)

/** Unbleached cloth: quieter than cream, with a deep teal. */
val Linen = Palette(
    paper = Color(0xFFF1EEE8), surface = Color(0xFFE8E3DA), ink = Color(0xFF2C2925), muted = Color(0xFF6B655C),
    line = Color(0xFFD9D2C6), accent = Color(0xFF3F6E6A), onAccent = Color(0xFFF6FBF9), isDark = false,
)

/** Pale green, restful in daylight. */
val Sage = Palette(
    paper = Color(0xFFE6EADC), surface = Color(0xFFDCE2D0), ink = Color(0xFF252C23), muted = Color(0xFF5D6656),
    line = Color(0xFFCBD3BD), accent = Color(0xFF4A6B3F), onAccent = Color(0xFFF4F8EE), isDark = false,
)

/** A blush of pink, with wine-red ink. */
val Rose = Palette(
    paper = Color(0xFFF6E9E4), surface = Color(0xFFEEDDD6), ink = Color(0xFF35242A), muted = Color(0xFF75595F),
    line = Color(0xFFE2CCC4), accent = Color(0xFFA23E52), onAccent = Color(0xFFFFF6F5), isDark = false,
)

/** Soft grey-blue, for those who find warm paper yellow. */
val Mist = Palette(
    paper = Color(0xFFE9ECEE), surface = Color(0xFFDFE3E7), ink = Color(0xFF23292F), muted = Color(0xFF5E6670),
    line = Color(0xFFCDD3D9), accent = Color(0xFF3B6386), onAccent = Color(0xFFF4F8FC), isDark = false,
)

/** Lamp-lit brown rather than grey. */
val Dusk = Palette(
    paper = Color(0xFF1A1613), surface = Color(0xFF26201B), ink = Color(0xFFE4D8C8), muted = Color(0xFFA39483),
    line = Color(0xFF3A312A), accent = Color(0xFFE0936F), onAccent = Color(0xFF2A1208), isDark = true,
)

/** Dark chocolate with cream ink and caramel. */
val Cocoa = Palette(
    paper = Color(0xFF2B211B), surface = Color(0xFF372B23), ink = Color(0xFFEADBC6), muted = Color(0xFFB29E88),
    line = Color(0xFF47392E), accent = Color(0xFFE0A867), onAccent = Color(0xFF2A1806), isDark = true,
)

/** Deep green, like a reading room. */
val Forest = Palette(
    paper = Color(0xFF18201B), surface = Color(0xFF212B24), ink = Color(0xFFD6DDCF), muted = Color(0xFF9AA693),
    line = Color(0xFF2F3B32), accent = Color(0xFF9CC08F), onAccent = Color(0xFF14200F), isDark = true,
)

/** Blue-grey night. */
val Slate = Palette(
    paper = Color(0xFF1B2026), surface = Color(0xFF252B33), ink = Color(0xFFD9DEE4), muted = Color(0xFF9AA3AD),
    line = Color(0xFF343C46), accent = Color(0xFF8EB4D8), onAccent = Color(0xFF0F1C29), isDark = true,
)

/** Amber text on near black: almost no blue, for the last pages before sleep. */
val Ember = Palette(
    paper = Color(0xFF120D09), surface = Color(0xFF1E1610), ink = Color(0xFFE9B47A), muted = Color(0xFFB08558),
    line = Color(0xFF2E2218), accent = Color(0xFFF0A060), onAccent = Color(0xFF241205), isDark = true,
)

/** True black for OLED, with dimmer ink to avoid glare. */
val Night = Dusk.copy(
    paper = Color.Black, surface = Color(0xFF16120F), ink = Color(0xFFC9BCAB), muted = Color(0xFF93867A),
)

val LocalPalette = staticCompositionLocalOf { Paper }

val palette: Palette @Composable get() = LocalPalette.current

@Composable
fun paletteFor(choice: ThemeChoice) = when (choice) {
    ThemeChoice.Auto -> if (isSystemInDarkTheme()) Dusk else Paper
    ThemeChoice.Paper -> Paper
    ThemeChoice.Sepia -> Sepia
    ThemeChoice.Linen -> Linen
    ThemeChoice.Sage -> Sage
    ThemeChoice.Rose -> Rose
    ThemeChoice.Mist -> Mist
    ThemeChoice.Dusk -> Dusk
    ThemeChoice.Cocoa -> Cocoa
    ThemeChoice.Forest -> Forest
    ThemeChoice.Slate -> Slate
    ThemeChoice.Ember -> Ember
    ThemeChoice.Night -> Night
}

object Type {
    val display = TextStyle(fontFamily = FontFamily.Serif, fontSize = 34.sp, lineHeight = 40.sp, letterSpacing = (-0.5).sp)
    val title = TextStyle(fontFamily = FontFamily.Serif, fontSize = 20.sp, lineHeight = 26.sp)
    val body = TextStyle(fontSize = 16.sp, lineHeight = 23.sp)
    val label = TextStyle(fontSize = 14.sp, lineHeight = 19.sp, fontWeight = FontWeight.Medium)
    val small = TextStyle(fontSize = 12.sp, lineHeight = 16.sp)
}

@Composable
fun RectoTheme(colors: Palette, content: @Composable () -> Unit) {
    // Material is used only for sheets and ripples; map what those read.
    val base = if (colors.isDark) darkColorScheme() else lightColorScheme()
    val scheme = base.copy(
        primary = colors.accent, onPrimary = colors.onAccent, background = colors.paper, onBackground = colors.ink,
        surface = colors.paper, onSurface = colors.ink, onSurfaceVariant = colors.muted,
        surfaceContainerLow = colors.surface, outline = colors.line,
    )
    CompositionLocalProvider(LocalPalette provides colors) {
        MaterialTheme(colorScheme = scheme, content = content)
    }
}
