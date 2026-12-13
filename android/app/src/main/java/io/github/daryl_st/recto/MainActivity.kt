package io.github.daryl_st.recto

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.ReportDrawnWhen
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import io.github.daryl_st.recto.ui.App
import io.github.daryl_st.recto.ui.AppModel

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
                onPickFile = { picker.launch(arrayOf("application/epub+zip", "text/plain")) },
                onPickFolder = { folderPicker.launch(null) },
            )
            ReportDrawnWhen { model.shelf != null }
        }
    }

    override fun onStart() {
        super.onStart()
        model.onReturn()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        openFrom(intent)
    }

    private fun openFrom(intent: Intent) {
        if (intent.action == Intent.ACTION_VIEW) intent.data?.let(model::open)
    }
}
