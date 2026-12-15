package com.ryuk.recto.ui

/** "25 min", "1 h" or "1 h 5 min". */
fun duration(seconds: Long): String {
    val minutes = (seconds + 30) / 60
    return when {
        minutes < 60 -> "$minutes min"
        minutes % 60 == 0L -> "${minutes / 60} h"
        else -> "${minutes / 60} h ${minutes % 60} min"
    }
}
