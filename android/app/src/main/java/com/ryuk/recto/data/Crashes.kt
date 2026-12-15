package com.ryuk.recto.data

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.os.Build
import java.io.File
import java.time.Instant

/**
 * Keeps a note of the last time Recto stopped by itself, so the reader can
 * pass it on if they want to. Nothing leaves the phone unless they share it.
 */
object Crashes {
    @Volatile private var installed = false

    /** Writes down a crash in Kotlin code just before the app stops. */
    fun install(context: Context) {
        if (installed) return
        installed = true
        val file = file(context)
        val about = about(context)
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, error ->
            runCatching {
                file.writeText("$about\nThread: ${thread.name}\nAt: ${Instant.now()}\n\n${error.stackTraceToString().take(LONGEST)}")
            }
            previous?.uncaughtException(thread, error)
        }
    }

    /**
     * What went wrong last time, once: a crash written down by [install], or
     * one that Android saw, such as in native code or a freeze.
     */
    fun takeLast(context: Context): String? {
        val file = file(context)
        val written = runCatching { file.takeIf { it.exists() }?.readText() }.getOrNull()
        file.delete()
        val seen = seenAndroid(context)
        return written ?: seen
    }

    private fun seenAndroid(context: Context): String? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return null
        val prefs = context.getSharedPreferences("crashes", Context.MODE_PRIVATE)
        val since = prefs.getLong("seen", 0)
        val exits = runCatching {
            context.getSystemService(ActivityManager::class.java).getHistoricalProcessExitReasons(null, 0, 5)
        }.getOrNull().orEmpty()
        prefs.edit().putLong("seen", exits.maxOfOrNull { it.timestamp } ?: since).apply()
        // The first time, older exits are not news.
        if (since == 0L) return null
        val exit = exits.firstOrNull { it.timestamp > since && it.reason in STOPPED } ?: return null
        val kind = when (exit.reason) {
            ApplicationExitInfo.REASON_CRASH_NATIVE -> "Crash in native code"
            ApplicationExitInfo.REASON_ANR -> "Stopped responding"
            else -> "Crash"
        }
        val trace = if (exit.reason == ApplicationExitInfo.REASON_ANR) {
            runCatching { exit.traceInputStream?.use { it.readBytes().decodeToString().take(LONGEST) } }.getOrNull()
        } else {
            null
        }
        return "${about(context)}\n$kind\nAt: ${Instant.ofEpochMilli(exit.timestamp)}\n${exit.description.orEmpty()}\n\n${trace.orEmpty()}".trimEnd()
    }

    private fun about(context: Context): String {
        val version = runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull()
        return "Recto ${version.orEmpty()} (${context.packageName})\nAndroid ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}), ${Build.MANUFACTURER} ${Build.MODEL}"
    }

    private fun file(context: Context) = File(context.filesDir, "last-crash.txt")

    private const val LONGEST = 48_000
    private val STOPPED = setOf(ApplicationExitInfo.REASON_CRASH, ApplicationExitInfo.REASON_CRASH_NATIVE, ApplicationExitInfo.REASON_ANR)
}
