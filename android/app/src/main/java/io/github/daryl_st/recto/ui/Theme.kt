package io.github.daryl_st.recto.ui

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
import io.github.daryl_st.recto.data.ThemeChoice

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

/** Lamp-lit brown rather than grey. */
val Dusk = Palette(
    paper = Color(0xFF1A1613), surface = Color(0xFF26201B), ink = Color(0xFFE4D8C8), muted = Color(0xFFA39483),
    line = Color(0xFF3A312A), accent = Color(0xFFE0936F), onAccent = Color(0xFF2A1208), isDark = true,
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
    ThemeChoice.Dusk -> Dusk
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
