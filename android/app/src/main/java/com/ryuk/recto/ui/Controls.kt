package com.ryuk.recto.ui

import androidx.compose.foundation.horizontalScroll
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.util.lerp
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat

/** A sheet of controls that opens fully and scrolls if it must. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BottomSheet(
    onClose: () -> Unit,
    scrim: Color = BottomSheetDefaults.ScrimColor,
    spacing: Arrangement.Vertical = Arrangement.spacedBy(20.dp),
    side: Dp = 28.dp,
    content: @Composable ColumnScope.() -> Unit,
) {
    val height = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.height.toDp() }
    // Over a book read at night, the sheet is as warm and dark as the page.
    val filter = LocalNightFilter.current
    ModalBottomSheet(
        onDismissRequest = onClose, containerColor = filter.over(palette.surface), contentColor = palette.ink, scrimColor = scrim,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
    ) {
        // The sheet has its own window, which must follow theme changes too.
        val window = (LocalView.current.parent as? DialogWindowProvider)?.window
        val light = !palette.isDark
        LaunchedEffect(window, light) {
            val bars = WindowCompat.getInsetsController(window ?: return@LaunchedEffect, window.decorView)
            bars.isAppearanceLightStatusBars = light
            bars.isAppearanceLightNavigationBars = light
        }
        Column(
            // A sheet that reaches the status bar never comes to rest: its padding
            // there changes its height, and that moves it again.
            Modifier
                .fillMaxWidth()
                .heightIn(max = height * 0.84f)
                .nightFilter(filter)
                .background(if (filter.isOff) Color.Transparent else palette.surface)
                .verticalScroll(rememberScrollState())
                .padding(start = side, end = side, bottom = 20.dp),
            spacing, content = content,
        )
    }
}

/** A quiet action in the accent color. */
@Composable
fun TextButton(text: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Box(
        modifier.clip(CircleShape).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 24.dp, vertical = 14.dp),
        Alignment.Center,
    ) { Words(text, Type.label, color = palette.accent) }
}

/** One of several choices; the chosen one is filled. */
@Composable
fun Chip(label: String, chosen: Boolean, onClick: () -> Unit) {
    // The visible pill is smaller than the area that reacts to touch.
    Box(
        Modifier.heightIn(min = 48.dp).clip(CircleShape).selectable(chosen, role = Role.RadioButton, onClick = onClick),
        Alignment.Center,
    ) {
        Words(
            label, Type.label,
            Modifier
                .clip(CircleShape)
                .background(if (chosen) palette.ink else Color.Transparent)
                .border(1.dp, if (chosen) palette.ink else palette.line, CircleShape)
                .padding(horizontal = 15.dp, vertical = 7.dp),
            if (chosen) palette.paper else palette.ink, maxLines = 1,
        )
    }
}

/** A full-width row that does something, with an optional explanation. */
@Composable
fun ActionRow(title: String, detail: String? = null, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Column(
        modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(role = Role.Button, onClick = onClick).padding(vertical = 8.dp),
        Arrangement.Center,
    ) {
        Words(title, Type.body)
        if (detail != null) Words(detail, Type.small, Modifier.padding(top = 2.dp), palette.muted)
    }
}

@Composable
fun Stepper(label: String, value: String, range: IntRange, current: Int, onChange: (Int) -> Unit) {
    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
        Words(label, Type.body)
        Row(verticalAlignment = Alignment.CenterVertically) {
            StepButton("$label, less", current > range.first, MinusIcon) { onChange(current - 1) }
            Words(value, Type.label, Modifier.width(76.dp).semantics { contentDescription = "$label $value" }, align = TextAlign.Center)
            StepButton("$label, more", current < range.last, PlusIcon) { onChange(current + 1) }
        }
    }
}

@Composable
private fun StepButton(label: String, enabled: Boolean, icon: DrawScope.(Color) -> Unit, onClick: () -> Unit) {
    val color = if (enabled) palette.ink else palette.line
    Box(
        Modifier
            .size(48.dp)
            .clip(CircleShape)
            .background(palette.paper)
            .clickable(enabled, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        Alignment.Center,
    ) { Canvas(Modifier.size(16.dp)) { icon(color) } }
}

@Composable
fun Toggle(label: String, on: Boolean, onChange: (Boolean) -> Unit) {
    val knob by animateFloatAsState(if (on) 1f else 0f, tween(160), label = "toggle")
    val colors = palette
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(on, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Words(label, Type.body, Modifier.weight(1f).padding(end = 16.dp))
        Canvas(Modifier.size(width = 46.dp, height = 28.dp)) {
            val radius = size.height / 2
            // Off is an outline with a dark knob, so that it can be seen against any background.
            val border = 1.5.dp.toPx()
            drawRoundRect(lerp(colors.muted, colors.accent, knob), cornerRadius = CornerRadius(radius))
            if (knob < 1f) {
                drawRoundRect(
                    lerp(colors.surface, colors.accent, knob), Offset(border, border), Size(size.width - 2 * border, size.height - 2 * border),
                    CornerRadius(radius - border),
                )
            }
            drawCircle(lerp(colors.muted, colors.paper, knob), radius - lerp(7.dp.toPx(), 4.dp.toPx(), knob), Offset(radius + (size.width - 2 * radius) * knob, radius))
        }
    }
}

/**
 * Scrolls sideways, and fades out at an edge where there is more to see,
 * so that the last chip shows it goes on instead of being cut mid-word.
 */
@Composable
fun Modifier.sideways(): Modifier {
    val state = rememberScrollState()
    return this
        .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
        .drawWithContent {
            drawContent()
            val fade = 28.dp.toPx()
            if (state.value > 0) {
                drawRect(Brush.horizontalGradient(0f to Color.Transparent, 1f to Color.Black, endX = fade), size = Size(fade, size.height), blendMode = BlendMode.DstIn)
            }
            if (state.value < state.maxValue) {
                drawRect(
                    Brush.horizontalGradient(0f to Color.Black, 1f to Color.Transparent, startX = size.width - fade, endX = size.width),
                    Offset(size.width - fade, 0f), Size(fade, size.height), blendMode = BlendMode.DstIn,
                )
            }
        }
        .horizontalScroll(state)
}
