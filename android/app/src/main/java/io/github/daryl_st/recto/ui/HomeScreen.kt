package io.github.daryl_st.recto.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.daryl_st.recto.core.StoredBook

val CoverShape = RoundedCornerShape(topStart = 3.dp, bottomStart = 3.dp, topEnd = 8.dp, bottomEnd = 8.dp)

@Composable
fun HomeScreen(model: AppModel, coverModifier: @Composable (Long) -> Modifier, onPick: () -> Unit) {
    val books = model.library.books ?: return
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    Box(Modifier.fillMaxSize().background(palette.paper)) {
        if (books.isEmpty()) {
            Empty(onPick)
            return@Box
        }
        LazyVerticalGrid(
            GridCells.Adaptive(96.dp),
            contentPadding = PaddingValues(
                start = 24.dp, end = 24.dp,
                top = insets.calculateTopPadding() + 28.dp, bottom = insets.calculateBottomPadding() + 104.dp,
            ),
            horizontalArrangement = Arrangement.spacedBy(20.dp),
            verticalArrangement = Arrangement.spacedBy(24.dp),
        ) {
            item(span = { GridItemSpan(maxLineSpan) }) { Continue(books.first(), model, coverModifier) }
            if (books.size > 1) {
                item(span = { GridItemSpan(maxLineSpan) }) {
                    Words("On your shelf", Type.title, Modifier.padding(top = 12.dp))
                }
                items(books.drop(1), key = { it.id }) { Shelved(it, model, coverModifier) }
            }
        }
        // Books fade out beneath the button instead of meeting a hard bar.
        Box(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .background(Brush.verticalGradient(listOf(palette.paper.copy(alpha = 0f), palette.paper)))
                .padding(top = 32.dp, bottom = insets.calculateBottomPadding() + 20.dp),
            Alignment.Center,
        ) { PrimaryButton("Open a book", onClick = onPick) }
    }
}

@Composable
private fun Empty(onPick: () -> Unit) {
    Column(
        Modifier.fillMaxSize().padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Words("Recto", Type.display)
        Spacer(Modifier.height(12.dp))
        Words(
            "Pick a book from your phone.\nIt stays where it is.", Type.body, color = palette.muted, align = TextAlign.Center,
        )
        Spacer(Modifier.height(32.dp))
        PrimaryButton("Open a book", onClick = onPick)
    }
}

@Composable
private fun Continue(book: StoredBook, model: AppModel, coverModifier: @Composable (Long) -> Modifier) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClickLabel = "Continue reading") { model.open(book) },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(book, model, coverModifier(book.id).width(136.dp))
        Column(Modifier.padding(start = 22.dp, end = 4.dp)) {
            Words(book.title, Type.title.copy(fontSize = Type.title.fontSize * 1.2f, lineHeight = Type.title.lineHeight * 1.2f), maxLines = 4)
            if (book.author.isNotEmpty()) {
                Words(book.author, Type.label, Modifier.padding(top = 6.dp), palette.muted, maxLines = 2)
            }
            Progress(book.progress, Modifier.padding(top = 20.dp))
            Words("${percent(book.progress)} read", Type.small, Modifier.padding(top = 8.dp), palette.muted)
        }
    }
}

@Composable
private fun Shelved(book: StoredBook, model: AppModel, coverModifier: @Composable (Long) -> Modifier) {
    Column(Modifier.clickable { model.open(book) }) {
        Cover(book, model, coverModifier(book.id).fillMaxWidth())
        Words(book.title, Type.label, Modifier.padding(top = 8.dp), maxLines = 2)
        Words(percent(book.progress), Type.small, Modifier.padding(top = 2.dp), palette.muted)
    }
}

@Composable
private fun Progress(value: Float, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(3.dp).clip(RoundedCornerShape(2.dp)).background(palette.line).clearAndSetSemantics {}) {
        Box(Modifier.fillMaxWidth(value.coerceIn(0f, 1f)).height(3.dp).background(palette.accent))
    }
}

@Composable
fun Cover(book: StoredBook, model: AppModel, modifier: Modifier) {
    LaunchedEffect(book.id) { model.loadCover(book.id) }
    Box(modifier.aspectRatio(0.68f).clip(CoverShape)) {
        val bitmap = model.covers[book.id]
        if (bitmap != null) {
            Image(bitmap.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        } else {
            val cloth = CLOTH[(book.title.hashCode() and Int.MAX_VALUE) % CLOTH.size]
            Box(Modifier.fillMaxSize().background(cloth).padding(12.dp).semantics { contentDescription = "" }) {
                Words(book.title, Type.label.copy(fontFamily = Type.title.fontFamily), color = Color(0xFFFFF6E9), maxLines = 6)
            }
        }
    }
}

/** Book-cloth colors for books without a cover. */
private val CLOTH = listOf(0xFF7C3B26, 0xFF5B5A34, 0xFF2F5350, 0xFF6B4A2B, 0xFF5E3347, 0xFF3D4A63).map { Color(it) }

fun percent(progress: Float) = "${(progress * 100).toInt()}%"
