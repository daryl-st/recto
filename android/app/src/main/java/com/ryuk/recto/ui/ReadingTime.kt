package com.ryuk.recto.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import com.ryuk.recto.core.ReadingDay

fun duration(seconds: Long): String {
    val minutes = (seconds + 30) / 60
    return when {
        minutes < 60 -> "$minutes min"
        minutes % 60 == 0L -> "${minutes / 60} h"
        else -> "${minutes / 60} h ${minutes % 60} min"
    }
}

/** The last seven days, ending with [today]. Says nothing if there was no reading. */
@Composable
fun ReadingWeek(days: List<ReadingDay>, today: Long, modifier: Modifier = Modifier) {
    val week = List(7) { i -> days.firstOrNull { it.day == today - 6 + i }?.seconds ?: 0L }
    val total = week.sum()
    if (total < 60) return
    val colors = palette
    Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom) {
        Column(Modifier.weight(1f)) {
            Words(duration(total), Type.title)
            Words("read in the last seven days", Type.small, Modifier.padding(top = 2.dp), colors.muted)
        }
        Canvas(Modifier.width(112.dp).height(44.dp).clearAndSetSemantics {}) {
            val stroke = 8.dp.toPx()
            val step = (size.width - stroke) / 6
            val room = size.height - stroke
            week.forEachIndexed { i, seconds ->
                val x = stroke / 2 + i * step
                val bottom = size.height - stroke / 2
                val top = bottom - room * seconds / week.max()
                drawLine(if (seconds > 0) colors.accent else colors.line, Offset(x, bottom), Offset(x, top), stroke, StrokeCap.Round)
            }
        }
    }
}
