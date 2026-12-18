package com.ryuk.recto.data

import android.content.ContentProvider
import android.content.ContentValues
import android.database.Cursor
import android.database.MatrixCursor
import android.database.sqlite.SQLiteDatabase
import android.net.Uri
import java.io.File

/**
 * Minutes read each day, for Mettle (the same author's habit app) to count reading without
 * asking. Read-only, and only the day and its seconds: no titles, places or notes.
 * Only apps signed with a key in `reading_readers` may ask (see the manifest).
 *
 * `content://<app id>.reading/days?since=<day>` gives rows of (day, seconds), days counted
 * from 1970 where the reader is, oldest first; `since` defaults to 30 days back.
 */
class ReadingTimeProvider : ContentProvider() {
    override fun onCreate() = true

    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, selectionArgs: Array<out String>?, sortOrder: String?): Cursor {
        val out = MatrixCursor(arrayOf("day", "seconds"))
        if (uri.lastPathSegment != "days") return out
        val today = (System.currentTimeMillis() + java.util.TimeZone.getDefault().getOffset(System.currentTimeMillis())) / 86_400_000L
        val since = (uri.getQueryParameter("since")?.toLongOrNull() ?: (today - 30)).coerceIn(today - 400, today)
        val file = File(context!!.filesDir, "library.db")
        if (!file.exists()) return out
        // A reader of its own beside Recto's writer: the database is in WAL mode, so neither waits.
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READONLY).use { db ->
            db.rawQuery("SELECT day, SUM(seconds) FROM reading WHERE day >= ? GROUP BY day ORDER BY day", arrayOf(since.toString())).use { c ->
                while (c.moveToNext()) out.addRow(arrayOf<Any>(c.getLong(0), c.getLong(1)))
            }
        }
        return out
    }

    override fun getType(uri: Uri): String? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?) = 0
}
