package com.ryuk.recto.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.ryuk.recto.data.Migration

/** What the shelf's settings can start: each needs a file or folder chosen first. */
class LibraryActions(
    val pickFile: () -> Unit,
    val pickFolder: () -> Unit,
    val backUp: () -> Unit,
    val restore: () -> Unit,
    val bringOver: (Migration.App) -> Unit,
    val chooseSync: () -> Unit,
)

/** Everything that is set once: where books come from, how reading behaves, backup and sync. */
@Composable
fun SettingsPage(model: AppModel, actions: LibraryActions, onClose: () -> Unit) {
    BackHandler(onBack = onClose)
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    val settings = model.settings
    Column(Modifier.fillMaxSize().background(palette.paper).padding(top = insets.calculateTopPadding())) {
        Row(Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton("Back to the shelf", onClick = onClose, draw = BackIcon)
            Words("Settings", Type.title, Modifier.weight(1f).padding(start = 12.dp).semantics { heading() })
        }
        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = insets.calculateBottomPadding() + 32.dp),
        ) {
            item("books") {
                Section("Your books", note = if (model.library.folders.isEmpty()) DOWNLOADS_NOTE else null) {
                    for (folder in model.library.folders) {
                        val detail = when {
                            folder.id in model.scanner.unreachable -> "Recto can't reach this folder right now"
                            folder.books == 1u -> "1 book"
                            else -> "${folder.books} books"
                        }
                        Removable(folder.name, detail, "Remove ${folder.name} from Recto") { model.scanner.remove(folder) }
                    }
                    ActionRow("Add a folder", "Its books join your shelf, and new ones will too.", onClick = actions.pickFolder)
                    ActionRow("Open a single book", onClick = actions.pickFile)
                    if (model.library.folders.isNotEmpty()) ActionRow("Look for new books", model.scanner.status, onClick = model.scanner::scan)
                }
            }
            item("reading") {
                Section("While reading") {
                    Toggle("Turn pages with the volume keys", settings.volumeKeys) { settings.chooseControls(volumeKeys = it) }
                    Toggle("Touch either side to go forward", settings.tapsForward) { settings.chooseControls(tapsForward = it) }
                    Toggle("Slide along the left edge for brightness", settings.edgeBrightness) { settings.chooseControls(edgeBrightness = it) }
                    if (settings.brightness != null) ActionRow("Use the phone's brightness") { settings.dim(null) }
                    Words("The screen", Type.body, Modifier.padding(top = 10.dp, bottom = 2.dp))
                    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(bottom = 4.dp), Arrangement.spacedBy(8.dp)) {
                        for ((label, value) in listOf("Turns freely" to null, "Upright" to "portrait", "Sideways" to "landscape")) {
                            Chip(label, settings.orientation == value) { settings.chooseOrientation(value) }
                        }
                    }
                }
            }
            item("sync") {
                val sync = model.sync
                Section("Sync", note = if (sync.folder == null) SYNC_NOTE else null) {
                    if (sync.folder == null) {
                        ActionRow("Choose a sync folder", "Reading places and notes stay the same on each device.", onClick = actions.chooseSync)
                    } else {
                        val detail = sync.status ?: sync.syncedAt.takeIf { it > 0 }?.let { "Synced ${syncTime(it)}" }
                            ?: "Reading places and notes stay the same on each device"
                        Removable(sync.folderName, detail, "Stop syncing", sync::stop)
                        ActionRow("Sync now", onClick = sync::now)
                    }
                }
            }
            item("backup") {
                Section("Backup", note = "A backup holds reading places, notes, collections and settings. Restoring adds to what is here and deletes nothing.") {
                    if (!model.library.books.isNullOrEmpty()) ActionRow("Save a backup", onClick = actions.backUp)
                    ActionRow("Restore a backup", onClick = actions.restore)
                }
            }
            item("other apps") {
                Section("Coming from another app", note = "Reading places, highlights and notes come over. Nothing is changed in the other app.") {
                    val running = model.migration.status
                    if (running != null) {
                        Words(running, Type.small, Modifier.padding(vertical = 16.dp), palette.muted)
                    } else {
                        ActionRow("KOReader", "From the folders it keeps next to your books") { actions.bringOver(Migration.App.KOReader) }
                        ActionRow("ReadEra", "From a backup it saved") { actions.bringOver(Migration.App.ReadEra) }
                        ActionRow("Moon+ Reader", "From a backup it saved") { actions.bringOver(Migration.App.Moon) }
                    }
                }
            }
            item("about") {
                val context = LocalContext.current
                val version = runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull().orEmpty()
                Column(Modifier.fillMaxWidth().padding(top = 36.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    Words("Recto", Type.title.copy(fontSize = Type.title.fontSize * 0.9f), color = palette.muted)
                    Words("Version $version · Free software under the GNU AGPL", Type.small, Modifier.padding(top = 2.dp), palette.muted)
                }
            }
        }
    }
}

/** A small heading, the rows on a card of their own, and a note below if they need one. */
@Composable
private fun Section(title: String, note: String? = null, content: @Composable () -> Unit) {
    Column(Modifier.padding(top = 24.dp)) {
        Words(title, Type.small, Modifier.padding(start = 4.dp, bottom = 8.dp).semantics { heading() }, palette.muted)
        Column(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(palette.surface).padding(horizontal = 18.dp, vertical = 6.dp),
        ) { content() }
        if (note != null) Words(note, Type.small, Modifier.padding(start = 4.dp, end = 4.dp, top = 8.dp), palette.muted)
    }
}
