package com.ryuk.recto.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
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
import com.ryuk.recto.data.SCREEN_ON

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
    val list = rememberLazyListState()
    // The large title scrolls away, and a small one takes its place.
    val scrolled by remember { derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > 60 } }
    val small by animateFloatAsState(if (scrolled) 1f else 0f, tween(160), label = "title")
    Column(Modifier.fillMaxSize().background(palette.paper).padding(top = insets.calculateTopPadding())) {
        Row(Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton("Back to the shelf", onClick = onClose, draw = BackIcon)
            Words("Settings", Type.title, Modifier.weight(1f).padding(start = 12.dp).graphicsLayer { alpha = small }.clearAndSetSemantics {})
        }
        LazyColumn(
            Modifier.fillMaxSize(),
            state = list,
            contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = insets.calculateBottomPadding() + 32.dp),
        ) {
            item("title") {
                Words("Settings", Type.display, Modifier.padding(start = 4.dp, top = 4.dp).semantics { heading() })
            }
            item("books") {
                Section("Your books", note = if (model.library.folders.isEmpty()) DOWNLOADS_NOTE else null) {
                    for (folder in model.library.folders) {
                        val detail = when {
                            folder.id in model.scanner.unreachable -> "Recto can't reach this folder right now"
                            folder.books == 1u -> "1 book"
                            else -> "${folder.books} books"
                        }
                        row { Removable(folder.name, detail, "Remove ${folder.name} from Recto") { model.scanner.remove(folder) } }
                    }
                    row { Opens("Add a folder", "Its books join your shelf, and new ones will too.", onClick = actions.pickFolder) }
                    row { Opens("Open a single book", onClick = actions.pickFile) }
                    if (model.library.folders.isNotEmpty()) row { Opens("Look for new books", model.scanner.status, onClick = model.scanner::scan) }
                }
            }
            item("reading") {
                Section("While reading") {
                    row { Toggle("Turn pages with the volume keys", settings.volumeKeys) { settings.chooseControls(volumeKeys = it) } }
                    row { Toggle("Touch either side to go forward", settings.tapsForward) { settings.chooseControls(tapsForward = it) } }
                    row { Toggle("Slide up or down the left side for brightness", settings.edgeBrightness) { settings.chooseControls(edgeBrightness = it) } }
                    if (settings.brightness != null) row { Opens("Use the phone's brightness") { settings.dim(null) } }
                    row {
                        Column(Modifier.padding(vertical = 10.dp)) {
                            Words("Keep the screen on", Type.body, Modifier.padding(bottom = 4.dp))
                            Row(Modifier.fillMaxWidth().sideways(), Arrangement.spacedBy(8.dp)) {
                                for (minutes in SCREEN_ON) {
                                    val label = when (minutes) {
                                        0 -> "Like the phone"
                                        -1 -> "Always"
                                        else -> "$minutes min"
                                    }
                                    Chip(label, settings.screenOn == minutes) { settings.chooseScreenOn(minutes) }
                                }
                            }
                            Words("After the last touch, while reading.", Type.small, Modifier.padding(top = 4.dp), palette.muted)
                        }
                    }
                    row {
                        Column(Modifier.padding(vertical = 10.dp)) {
                            Words("The screen", Type.body, Modifier.padding(bottom = 4.dp))
                            Row(Modifier.fillMaxWidth().sideways(), Arrangement.spacedBy(8.dp)) {
                                for ((label, value) in listOf("Turns freely" to null, "Upright" to "portrait", "Sideways" to "landscape")) {
                                    Chip(label, settings.orientation == value) { settings.chooseOrientation(value) }
                                }
                            }
                        }
                    }
                }
            }
            item("sync") {
                val sync = model.sync
                Section("Sync", note = if (sync.folder == null) SYNC_NOTE else null) {
                    if (sync.folder == null) {
                        row { Opens("Choose a sync folder", "Reading places and notes stay the same on each device.", onClick = actions.chooseSync) }
                    } else {
                        val detail = sync.status ?: sync.syncedAt.takeIf { it > 0 }?.let { "Synced ${syncTime(it)}" }
                            ?: "Reading places and notes stay the same on each device"
                        row { Removable(sync.folderName, detail, "Stop syncing", sync::stop) }
                        row { Opens("Sync now", onClick = sync::now) }
                    }
                }
            }
            item("backup") {
                Section("Backup", note = "A backup holds reading places, notes, collections and settings. Restoring adds to what is here and deletes nothing.") {
                    if (!model.library.books.isNullOrEmpty()) row { Opens("Save a backup", onClick = actions.backUp) }
                    row { Opens("Restore a backup", onClick = actions.restore) }
                }
            }
            item("other apps") {
                Section("Coming from another app", note = "Reading places, highlights and notes come over. Nothing is changed in the other app.") {
                    val running = model.migration.status
                    if (running != null) {
                        row { Words(running, Type.small, Modifier.padding(vertical = 16.dp), palette.muted) }
                    } else {
                        row { Opens("KOReader", "From the folders it keeps next to your books") { actions.bringOver(Migration.App.KOReader) } }
                        row { Opens("ReadEra", "From a backup it saved") { actions.bringOver(Migration.App.ReadEra) } }
                        row { Opens("Moon+ Reader", "From a backup it saved") { actions.bringOver(Migration.App.Moon) } }
                    }
                }
            }
            item("about") {
                val context = LocalContext.current
                val version = runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull().orEmpty()
                SignOff(version)
            }
        }
    }
}

/** The foot of Settings: the name, who made it, and the version, set like the last page of a book. */
@Composable
private fun SignOff(version: String) {
    val colors = palette
    // The heart beats once when the signature is touched, and is still otherwise.
    val beat = remember { Animatable(1f) }
    val scope = rememberCoroutineScope()
    Column(
        Modifier.fillMaxWidth().padding(top = 48.dp, bottom = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.width(56.dp).height(1.dp).background(Brush.horizontalGradient(listOf(Color.Transparent, colors.line))))
            Canvas(Modifier.padding(horizontal = 12.dp).size(14.dp).graphicsLayer { scaleX = beat.value; scaleY = beat.value }.clearAndSetSemantics {}) {
                drawPath(heart(size.width, size.height), colors.accent)
            }
            Box(Modifier.width(56.dp).height(1.dp).background(Brush.horizontalGradient(listOf(colors.line, Color.Transparent))))
        }
        Words("Recto", Type.display, Modifier.padding(top = 14.dp))
        Words(
            buildAnnotatedString {
                append("made with love by ")
                withStyle(SpanStyle(color = colors.accent, fontWeight = FontWeight.SemiBold)) { append("Ryuk") }
            },
            Type.title.copy(fontStyle = FontStyle.Italic, fontSize = 17.sp),
            Modifier
                .padding(top = 2.dp)
                .clip(RoundedCornerShape(12.dp))
                .clickable(onClickLabel = "Feel the love") {
                    scope.launch {
                        beat.snapTo(1f)
                        beat.animateTo(1.45f, tween(110))
                        beat.animateTo(1f, spring(dampingRatio = 0.35f, stiffness = 500f))
                    }
                }
                .heightIn(min = 48.dp)
                .padding(horizontal = 12.dp)
                .wrapContentHeight(),
            colors.muted,
        )
        Words("Version $version  ·  Free software under the GNU AGPL", Type.small, Modifier.padding(top = 10.dp), colors.muted.copy(alpha = 0.8f))
    }
}

/** A heart filling a box of the given size, point down. */
private fun heart(w: Float, h: Float) = Path().apply {
    moveTo(w / 2, h * 0.95f)
    cubicTo(w * 0.1f, h * 0.65f, -w * 0.05f, h * 0.3f, w * 0.25f, h * 0.1f)
    cubicTo(w * 0.4f, 0f, w * 0.5f, h * 0.12f, w / 2, h * 0.25f)
    cubicTo(w * 0.5f, h * 0.12f, w * 0.6f, 0f, w * 0.75f, h * 0.1f)
    cubicTo(w * 1.05f, h * 0.3f, w * 0.9f, h * 0.65f, w / 2, h * 0.95f)
    close()
}

/** The rows of one card, gathered so that a line can go between each two. */
private class Rows {
    val all = mutableListOf<@Composable () -> Unit>()
    fun row(content: @Composable () -> Unit) {
        all += content
    }
}

/** A small heading, the rows on a card of their own, and a note below if they need one. */
@Composable
private fun Section(title: String, note: String? = null, rows: Rows.() -> Unit) {
    val colors = palette
    Column(Modifier.padding(top = 24.dp)) {
        Words(title, Type.small, Modifier.padding(start = 4.dp, bottom = 8.dp).semantics { heading() }, colors.muted)
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(colors.surface).padding(horizontal = 18.dp, vertical = 2.dp)) {
            Rows().apply(rows).all.forEachIndexed { i, row ->
                if (i > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(colors.line.copy(alpha = 0.7f)))
                row()
            }
        }
        if (note != null) Words(note, Type.small, Modifier.padding(start = 4.dp, end = 4.dp, top = 8.dp), colors.muted)
    }
}

/** A row that opens or starts something, with an arrow at the end. */
@Composable
private fun Opens(title: String, detail: String? = null, onClick: () -> Unit) {
    val muted = palette.muted
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(role = Role.Button, onClick = onClick).padding(vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Words(title, Type.body)
            if (detail != null) Words(detail, Type.small, Modifier.padding(top = 2.dp), muted)
        }
        Canvas(Modifier.size(14.dp).clearAndSetSemantics {}) { LaterIcon(muted) }
    }
}
