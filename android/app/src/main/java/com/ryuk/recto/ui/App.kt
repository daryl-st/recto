package com.ryuk.recto.ui

import androidx.activity.compose.LocalActivity
import android.content.pm.ActivityInfo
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
import androidx.compose.foundation.layout.Row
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
import androidx.compose.runtime.DisposableEffect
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.max
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.ryuk.recto.layout.PageFormat
import java.util.Locale
import kotlinx.coroutines.delay
import android.view.WindowManager
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput

@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
fun App(model: AppModel, window: Window, onPickFile: () -> Unit, onPickFolder: () -> Unit) {
    val colors = paletteFor(model.settings.theme)
    val margins = pageMargins(model.settings.style.marginDp.dp)
    var chrome by remember(model.isReading) { mutableStateOf(false) }
    UpdateFormat(model, margins)
    ScreenBrightness(window, model.settings.brightness.takeIf { model.isReading })
    if (model.isReading) KeepScreenOn(window, model.settings.screenOn, model.bedtime)
    ScreenTurn(model.settings.orientation.takeIf { model.isReading })
    SystemBars(window, visible = !model.isReading || chrome, dark = colors.isDark)

    RectoTheme(colors) {
        Box(Modifier.fillMaxSize().background(colors.paper)) {
            SharedTransitionLayout {
                AnimatedContent(
                    model.isReading,
                    transitionSpec = { fadeIn(tween(220)) togetherWith fadeOut(tween(220)) },
                    label = "screen",
                ) { reading ->
                    val scope = this
                    val shared: @Composable (Long) -> Modifier = { id ->
                        Modifier.sharedBounds(
                            rememberSharedContentState(id), scope,
                            enter = fadeIn(tween(180)), exit = fadeOut(tween(180)),
                            boundsTransform = { _: Rect, _: Rect -> spring(Spring.DampingRatioNoBouncy, 380f) },
                            resizeMode = androidx.compose.animation.SharedTransitionScope.ResizeMode.scaleToBounds(),
                            clipInOverlayDuringTransition = OverlayClip(MovingShape),
                        )
                    }
                    if (!reading) {
                        HomeScreen(model, shared, onPickFile, onPickFolder)
                    } else {
                        // While leaving, the reader is gone; its paper shrinks back into the cover.
                        val reader = model.reader.takeIf { model.isReading }
                        val bedtime = model.bedtime
                        val filter = NightFilter(model.settings.warmth, maxOf(model.settings.shade, bedtime.fade))
                        Box(
                            shared(model.openId).fillMaxSize().nightFilter(filter).pointerInput(bedtime) {
                                awaitEachGesture {
                                    awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                                    bedtime.touched()
                                }
                            },
                        ) {
                            val export = rememberExport(model, model.openId, model.reader?.info?.title.orEmpty())
                            CompositionLocalProvider(LocalNightFilter provides filter) {
                                ReaderScreen(
                                    reader, model.marks, model.bookFinder, model.lookup, model.settings, model.keys, model.aloud, bedtime, margins, chrome, { chrome = it }, model::close, export,
                                )
                            }
                            // Fading or dark, the first touch only brings the page back.
                            if (bedtime.fade > 0f) {
                                Box(
                                    Modifier.fillMaxSize().pointerInput(bedtime) {
                                        awaitEachGesture {
                                            awaitFirstDown(pass = PointerEventPass.Initial).consume()
                                            bedtime.touched()
                                            while (true) {
                                                val event = awaitPointerEvent(PointerEventPass.Initial)
                                                event.changes.forEach { it.consume() }
                                                if (event.changes.none { it.pressed }) break
                                            }
                                        }
                                    },
                                )
                            }
                        }
                    }
                }
            }
            model.message?.let { Notice(it, Modifier.align(Alignment.BottomCenter)) { model.message = null } }
            model.locked?.let { locked -> PasswordSheet(locked, model::unlock) }
        }
    }
}

/**
 * Keeps the screen on for [minutes] after the last touch while reading, or
 * always for -1. Once the sleep timer has run out, the phone decides again.
 */
@Composable
private fun KeepScreenOn(window: Window, minutes: Int, bedtime: Bedtime) {
    val last = bedtime.lastActive
    val isAsleep = bedtime.isAsleep
    LaunchedEffect(minutes, last, isAsleep) {
        if (minutes == 0 || isAsleep) {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            return@LaunchedEffect
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        if (minutes > 0) {
            delay(minutes * 60_000L - (android.os.SystemClock.elapsedRealtime() - last))
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
    }
    DisposableEffect(window) { onDispose { window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) } }
}

@Composable
private fun Notice(message: Message, modifier: Modifier, onDone: () -> Unit) {
    LaunchedEffect(message) {
        delay(5_000)
        onDone()
    }
    Row(
        modifier
            .padding(start = 24.dp, end = 24.dp, bottom = 128.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(palette.ink)
            .clickable(onClick = onDone)
            .padding(start = 20.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Words(message.text, Type.label, Modifier.weight(1f, fill = false).padding(top = 14.dp, bottom = 14.dp, end = 20.dp), palette.paper)
        if (message.action != null) {
            Words(
                message.action, Type.label,
                Modifier
                    .clickable(role = Role.Button) {
                        message.onAction()
                        onDone()
                    }
                    .padding(start = 12.dp, end = 20.dp, top = 15.dp, bottom = 15.dp),
                palette.paper.copy(alpha = 0.75f),
            )
        }
    }
}

/** Ignores whether the bars are showing, so text never shifts with them. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun pageMargins(chosen: Dp): PaddingValues {
    val direction = LocalLayoutDirection.current
    val safe = WindowInsets.systemBarsIgnoringVisibility.union(WindowInsets.displayCutout).asPaddingValues()
    val width = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() }
    // Long lines are tiring to read, so wide screens get wide margins.
    val side = max(chosen, (width - 620.dp) / 2)
    return PaddingValues(
        start = max(side, safe.calculateStartPadding(direction)), end = max(side, safe.calculateEndPadding(direction)),
        top = safe.calculateTopPadding() + PAGE_TOP, bottom = safe.calculateBottomPadding() + PAGE_BOTTOM,
    )
}

@Composable
private fun UpdateFormat(model: AppModel, margins: PaddingValues) {
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val size = LocalWindowInfo.current.containerSize
    val style = model.settings.style
    val assets = LocalContext.current.assets
    val format = with(density) {
        PageFormat(
            width = size.width - (margins.calculateStartPadding(direction) + margins.calculateEndPadding(direction)).roundToPx(),
            height = size.height - (margins.calculateTopPadding() + margins.calculateBottomPadding()).roundToPx(),
            textSize = style.textSize.sp.toPx(),
            density = this.density,
            locale = Locale.getDefault(),
            typeface = style.font.load(assets),
            lineSpacing = style.lineSpacing,
            bookStyle = style.bookStyle,
            continuous = style.scroll,
            justify = style.justify,
        )
    }
    if (format.width > 0 && format.height > 0) SideEffect { model.updateFormat(format) }
}

/** Keeps the screen turned one way while reading, if chosen. The library always turns freely. */
@Composable
private fun ScreenTurn(orientation: String?) {
    val activity = LocalActivity.current ?: return
    DisposableEffect(activity, orientation) {
        activity.requestedOrientation = when (orientation) {
            "portrait" -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
            "landscape" -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            else -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        }
        onDispose { activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED }
    }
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

/**
 * The cover's shape while it grows into the page. Equal corners, unlike the
 * cover's own: a clip with unequal ones is drawn through a mask the size of
 * the screen, which stayed in memory as some 50 MB for as long as the book
 * was open.
 */
private val MovingShape = androidx.compose.foundation.shape.RoundedCornerShape(6.dp)
