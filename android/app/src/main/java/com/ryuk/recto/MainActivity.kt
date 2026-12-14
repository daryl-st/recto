package com.ryuk.recto

import android.content.Intent
import android.os.Bundle
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.ReportDrawnWhen
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import com.ryuk.recto.ui.App
import com.ryuk.recto.ui.AppModel

/** File managers do not know most book formats and call them plain data, so that has to be allowed too. */
private val BOOK_TYPES = arrayOf(
    "application/epub+zip", "text/*", "application/pdf", "application/x-mobipocket-ebook", "application/vnd.amazon.ebook",
    "application/vnd.amazon.mobi8-ebook", "application/x-fictionbook+xml", "application/x-fictionbook", "application/vnd.comicbook+zip",
    "application/vnd.comicbook-rar", "application/x-cbz", "application/x-cbr", "application/zip", "application/x-rar-compressed",
    "application/vnd.rar", "application/octet-stream",
)

class MainActivity : ComponentActivity() {
    private val model by viewModels<AppModel>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (savedInstanceState == null) openFrom(intent)
        setContent {
            val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
                uri?.let(model::open)
            }
            BackHandler(model.isReading) { model.close() }
            val folderPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
                tree?.let(model.scanner::add)
            }
            App(
                model, window,
                onPickFile = { picker.launch(BOOK_TYPES) },
                onPickFolder = { folderPicker.launch(null) },
            )
            ReportDrawnWhen { model.shelf != null }
        }
    }

    override fun onStart() {
        super.onStart()
        model.onReturn()
    }

    override fun onStop() {
        super.onStop()
        model.onLeave()
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent) =
        model.keys.onKey(keyCode, isDown = true, event.repeatCount) || super.onKeyDown(keyCode, event)

    override fun onKeyUp(keyCode: Int, event: KeyEvent) =
        model.keys.onKey(keyCode, isDown = false, 0) || super.onKeyUp(keyCode, event)

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        openFrom(intent)
    }

    private fun openFrom(intent: Intent) {
        if (intent.action == Intent.ACTION_VIEW) intent.data?.let(model::open)
    }
}
