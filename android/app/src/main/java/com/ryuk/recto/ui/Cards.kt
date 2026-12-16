package com.ryuk.recto.ui

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.graphics.text.LineBreaker
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** A passage to share, and the book it comes from. A note goes with the text, not on the card. */
class Quote(val text: String, val title: String, val author: String, val note: String = "") {
    /** As plain text, for apps that take no pictures. */
    fun said(): String {
        val source = listOf(shownTitle(title), author).filter(String::isNotBlank).joinToString(", ")
        return listOf(text.trim(), note.trim(), if (source.isEmpty()) "" else "— $source").filter(String::isNotEmpty).joinToString("\n\n")
    }
}

/** The looks a card can have: the reader's own theme first. */
private val CARD_LOOKS = listOf(Paper, Sepia, Linen, Sage, Rose, Mist, Dusk, Cocoa, Forest, Ember, Night)

/**
 * Shows a quote as a card on a clean background with the book's title, and
 * shares it as a picture or as text. Nothing leaves the phone except through
 * the app that is chosen.
 */
@Composable
fun QuoteSheet(quote: Quote, onClose: () -> Unit) {
    val context = LocalContext.current
    val own = palette
    val looks = remember(own) { listOf(own) + CARD_LOOKS.filter { it != own } }
    var look by remember { mutableStateOf(own) }
    val card by produceState<Bitmap?>(null, look) { value = withContext(Dispatchers.Default) { quoteCard(quote, look) } }
    BottomSheet(onClose, spacing = Arrangement.spacedBy(16.dp)) {
        val shape = RoundedCornerShape(12.dp)
        Box(Modifier.fillMaxWidth().aspectRatio(CARD_WIDTH / CARD_HEIGHT.toFloat()).clip(shape).background(look.paper).border(1.dp, palette.line, shape)) {
            card?.let { Image(it.asImageBitmap(), "The card to share", Modifier.fillMaxWidth()) }
        }
        Row(Modifier.fillMaxWidth().sideways(), Arrangement.spacedBy(4.dp)) {
            for (choice in looks) Swatch(choice, choice == look) { look = choice }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            PrimaryButton("Share picture") {
                card?.let { sharePicture(context, it, "quote") }
                onClose()
            }
            TextButton("Share text") {
                shareText(context, quote.said())
                onClose()
            }
        }
    }
}

@Composable
internal fun Swatch(colors: Palette, chosen: Boolean, onClick: () -> Unit) {
    val ring = palette.accent
    Box(
        Modifier
            .size(48.dp)
            .clip(CircleShape)
            .clickable(role = Role.RadioButton, onClick = onClick)
            .semantics {
                contentDescription = "Card colors"
                selected = chosen
            },
        Alignment.Center,
    ) {
        Box(
            Modifier.size(32.dp).clip(CircleShape).background(colors.paper)
                .border(if (chosen) 2.dp else 1.dp, if (chosen) ring else palette.line, CircleShape),
            Alignment.Center,
        ) { Box(Modifier.size(10.dp).clip(CircleShape).background(colors.accent)) }
    }
}

const val CARD_WIDTH = 1080
const val CARD_HEIGHT = 1350

/** The longest passage a card holds before it is cut short. */
private const val LONGEST_QUOTE = 640

/** Draws [quote] on a card in the colors of [colors]. */
fun quoteCard(quote: Quote, colors: Palette): Bitmap {
    val bitmap = Bitmap.createBitmap(CARD_WIDTH, CARD_HEIGHT, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(bitmap)
    canvas.drawColor(colors.paper.toArgb())
    val margin = 112f
    val width = (CARD_WIDTH - 2 * margin).toInt()
    val serif = Typeface.SERIF

    // A large opening quote mark, the only ornament.
    val mark = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.create(serif, Typeface.BOLD)
        textSize = 220f
        color = colors.accent.toArgb()
    }
    canvas.drawText("“", margin - 12f, 300f, mark)

    val text = shortened(quote.text)
    val body = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = serif
        color = colors.ink.toArgb()
    }
    // As large as fits between the mark and the title.
    val top = 330f
    val bottom = CARD_HEIGHT - 340f
    var size = 66f
    var layout: StaticLayout
    while (true) {
        body.textSize = size
        layout = StaticLayout.Builder.obtain(text, 0, text.length, body, width)
            .setLineSpacing(0f, 1.32f)
            .setBreakStrategy(LineBreaker.BREAK_STRATEGY_HIGH_QUALITY)
            .setHyphenationFrequency(Layout.HYPHENATION_FREQUENCY_NORMAL)
            .build()
        if (layout.height <= bottom - top || size <= 34f) break
        size -= 3f
    }
    canvas.save()
    canvas.translate(margin, top + ((bottom - top) - layout.height).coerceAtLeast(0f) / 3)
    canvas.clipRect(0f, 0f, width.toFloat(), bottom - top)
    layout.draw(canvas)
    canvas.restore()

    // A short rule, then where it comes from.
    val rule = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = colors.accent.toArgb(); strokeWidth = 4f }
    val ruleY = CARD_HEIGHT - 290f
    canvas.drawLine(margin, ruleY, margin + 72f, ruleY, rule)
    val title = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.create(serif, Typeface.ITALIC)
        textSize = 40f
        color = colors.ink.toArgb()
    }
    val shown = TextUtils.ellipsize(shownTitle(quote.title), title, width.toFloat(), TextUtils.TruncateAt.END)
    canvas.drawText(shown, 0, shown.length, margin, ruleY + 66f, title)
    val small = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.SANS_SERIF
        textSize = 32f
        color = colors.muted.toArgb()
    }
    if (quote.author.isNotBlank()) {
        val author = TextUtils.ellipsize(quote.author, small, width.toFloat(), TextUtils.TruncateAt.END)
        canvas.drawText(author, 0, author.length, margin, ruleY + 116f, small)
    }
    signature(canvas, colors)
    return bitmap
}

/** "Read in Recto" in a corner, quietly: how others hear of the app. */
fun signature(canvas: Canvas, colors: Palette) {
    val paint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.create(Typeface.SERIF, Typeface.NORMAL)
        textSize = 30f
        letterSpacing = 0.06f
        color = colors.muted.toArgb()
        textAlign = Paint.Align.RIGHT
    }
    canvas.drawText("Read in Recto", canvas.width - 112f, canvas.height - 72f, paint)
}

/**
 * Spaces tidied, paragraphs kept, and a long passage cut at a word. A
 * passage taken from the middle of a sentence says so at that end.
 */
internal fun shortened(text: String): String {
    var tidy = text.replace("\uFFFC", "").lines().map { it.trim().replace(Regex("\\s+"), " ") }.filter(String::isNotEmpty).joinToString("\n")
    if (tidy.isEmpty()) return tidy
    if (tidy.length > LONGEST_QUOTE) {
        val cut = tidy.lastIndexOf(' ', LONGEST_QUOTE).takeIf { it > LONGEST_QUOTE / 2 } ?: LONGEST_QUOTE
        tidy = tidy.substring(0, cut)
    }
    tidy = tidy.trimEnd(',', ';', ':', ' ', '—', '-').trimStart(',', ';', ':', ')', ' ')
    if (tidy.isEmpty()) return tidy
    val start = if (tidy.first().isLowerCase()) "…" else ""
    val end = if (tidy.last() in ".!?…\"”’)") "" else "…"
    return start + tidy + end
}

/** Hands a picture to another app through a link that only that app may open. */
fun sharePicture(context: Context, bitmap: Bitmap, name: String) {
    val folder = File(context.cacheDir, "shared")
    // Only the latest is kept.
    folder.listFiles()?.forEach { it.delete() }
    folder.mkdirs()
    val file = File(folder, "$name.png")
    runCatching {
        file.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", file)
        val send = Intent(Intent.ACTION_SEND).setType("image/png").putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        send.clipData = ClipData.newRawUri("", uri)
        context.startActivity(Intent.createChooser(send, null))
    }
}

fun shareText(context: Context, text: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    // Translators are among the apps that take text.
    runCatching { context.startActivity(Intent.createChooser(send, null)) }
}
