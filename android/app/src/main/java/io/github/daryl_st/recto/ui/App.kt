package io.github.daryl_st.recto.ui

import android.view.Window
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionLayout
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsIgnoringVisibility
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.max
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import kotlinx.coroutines.delay

@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
fun App(model: AppModel, window: Window, onPick: () -> Unit) {
    val colors = paletteFor(model.settings.theme)
    val margins = pageMargins()
    var chrome by remember(model.openId) { mutableStateOf(false) }
    UpdateViewport(model, margins)
    SystemBars(window, visible = model.openId == null || chrome, dark = colors.isDark)

    RectoTheme(colors) {
        Box(Modifier.fillMaxSize().background(colors.paper)) {
            SharedTransitionLayout {
                AnimatedContent(
                    model.openId,
                    transitionSpec = { fadeIn(tween(220)) togetherWith fadeOut(tween(220)) },
                    label = "screen",
                ) { openId ->
                    val scope = this
                    val shared: @Composable (String) -> Modifier = { id ->
                        Modifier.sharedBounds(
                            rememberSharedContentState(id), scope,
                            enter = fadeIn(tween(180)), exit = fadeOut(tween(180)),
                            boundsTransform = { _: Rect, _: Rect -> spring(Spring.DampingRatioNoBouncy, 380f) },
                            resizeMode = androidx.compose.animation.SharedTransitionScope.ResizeMode.scaleToBounds(),
                            clipInOverlayDuringTransition = OverlayClip(CoverShape),
                        )
                    }
                    if (openId == null) {
                        HomeScreen(model, shared, onPick)
                    } else {
                        // While leaving, the reader is gone; its paper shrinks back into the cover.
                        val reader = model.reader.takeIf { model.openId == openId }
                        Box(shared(openId).fillMaxSize()) {
                            ReaderScreen(reader, model.settings, margins, chrome, { chrome = it }, model::close)
                        }
                    }
                }
            }
            model.message?.let { Notice(it, Modifier.align(Alignment.BottomCenter)) { model.message = null } }
        }
    }
}

@Composable
private fun Notice(text: String, modifier: Modifier, onDone: () -> Unit) {
    LaunchedEffect(text) {
        delay(5_000)
        onDone()
    }
    Words(
        text, Type.label,
        modifier
            .padding(start = 24.dp, end = 24.dp, bottom = 128.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(palette.ink)
            .clickable(onClick = onDone)
            .padding(horizontal = 20.dp, vertical = 14.dp),
        palette.paper,
    )
}

/** Ignores whether the bars are showing, so text never shifts with them. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun pageMargins(): PaddingValues {
    val direction = LocalLayoutDirection.current
    val safe = WindowInsets.systemBarsIgnoringVisibility.union(WindowInsets.displayCutout).asPaddingValues()
    val width = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() }
    // Long lines are tiring to read, so wide screens get wide margins.
    val side = max(26.dp, (width - 620.dp) / 2)
    return PaddingValues(
        start = max(side, safe.calculateStartPadding(direction)), end = max(side, safe.calculateEndPadding(direction)),
        top = safe.calculateTopPadding() + PAGE_TOP, bottom = safe.calculateBottomPadding() + PAGE_BOTTOM,
    )
}

@Composable
private fun UpdateViewport(model: AppModel, margins: PaddingValues) {
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val size = LocalWindowInfo.current.containerSize
    val viewport = with(density) {
        Viewport(
            width = size.width - (margins.calculateStartPadding(direction) + margins.calculateEndPadding(direction)).roundToPx(),
            height = size.height - (margins.calculateTopPadding() + margins.calculateBottomPadding()).roundToPx(),
            textSize = model.settings.textSize.sp.toPx(),
            density = this.density,
        )
    }
    if (viewport.width > 0 && viewport.height > 0) SideEffect { model.updateViewport(viewport) }
}

@Composable
private fun SystemBars(window: Window, visible: Boolean, dark: Boolean) {
    LaunchedEffect(visible, dark) {
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        controller.isAppearanceLightStatusBars = !dark
        controller.isAppearanceLightNavigationBars = !dark
        val bars = WindowInsetsCompat.Type.systemBars()
        if (visible) controller.show(bars) else controller.hide(bars)
    }
}
