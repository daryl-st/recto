package com.ryuk.recto.ui

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import android.view.accessibility.AccessibilityManager
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas as DrawArea
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredHeight
import androidx.compose.foundation.layout.requiredWidth
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import com.ryuk.recto.core.BookTime
import com.ryuk.recto.core.Period
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.Month
import java.time.YearMonth
import java.time.ZoneId
import java.time.format.TextStyle as NameStyle
import java.time.temporal.WeekFields
import java.util.Locale
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToLong
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.random.Random
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A month or a year in reading, the few facts worth telling. */
class Review(
    /** "November 2026" or "2026". */
    val name: String,
    val isYear: Boolean,
    /** The first day, and the day after the last. */
    val first: LocalDate,
    val end: LocalDate,
    val seconds: Long,
    val days: Int,
    val ofDays: Int,
    /** The most days read one after another, and the last of them. */
    val streak: Int,
    val streakEnd: Long?,
    /** The day with the most reading, and how much. */
    val busiest: Pair<LocalDate, Long>?,
    /** The day of the week with the most reading, once there is enough to tell. */
    val weekday: DayOfWeek?,
    /** The month with the most reading, for a year. */
    val month: Month?,
    /** The most read first. */
    val books: List<BookTime>,
    val finished: List<BookTime>,
    val speed: Speed?,
    val highlights: Long,
    /** Seconds on each day read, counted from 1970. */
    val dayTimes: Map<Long, Long>,
    /** Seconds in each month of a year, or on each day of a month. */
    val parts: List<Long>,
    /** Seconds on each day of the week, in the order of the reader's week. */
    val byWeekday: List<Long>,
    /** Words, and Chinese and Japanese characters, read steadily. */
    val words: Long,
    val chars: Long,
) {
    /** Too little to look back on. */
    val isEmpty get() = seconds < 60
}

fun monthReview(period: Period, month: YearMonth): Review =
    review(period, month.atDay(1), month.atEndOfMonth().plusDays(1), "${month.month.getDisplayName(NameStyle.FULL_STANDALONE, Locale.getDefault())} ${month.year}", false)

fun yearReview(period: Period, year: Int): Review =
    review(period, LocalDate.of(year, 1, 1), LocalDate.of(year + 1, 1, 1), "$year", true)

/** What [period], from [first] up to [end], comes to. */
fun review(period: Period, first: LocalDate, end: LocalDate, name: String, isYear: Boolean): Review {
    val days = period.days.filter { it.seconds > 0 }
    val dayTimes = days.groupBy { it.day }.mapValues { (_, d) -> d.sumOf { it.seconds } }
    val byWeekday = days.groupBy { LocalDate.ofEpochDay(it.day).dayOfWeek }.mapValues { (_, d) -> d.sumOf { it.seconds } }
    val byMonth = days.groupBy { LocalDate.ofEpochDay(it.day).month }.mapValues { (_, d) -> d.sumOf { it.seconds } }
    val ofDays = (end.toEpochDay() - first.toEpochDay()).toInt()
    val (streak, streakEnd) = longestRun(dayTimes.keys.toList())
    return Review(
        name = name,
        isYear = isYear,
        first = first,
        end = end,
        seconds = period.totals.seconds,
        days = dayTimes.size,
        ofDays = ofDays,
        streak = streak,
        streakEnd = streakEnd,
        busiest = dayTimes.maxByOrNull { it.value }?.let { LocalDate.ofEpochDay(it.key) to it.value },
        // One day of the week says little until there were a few.
        weekday = byWeekday.takeIf { it.size >= 2 && dayTimes.size >= 4 }?.maxByOrNull { it.value }?.key,
        month = byMonth.takeIf { isYear && it.size >= 2 }?.maxByOrNull { it.value }?.key,
        books = period.books.filter { it.seconds >= 60 },
        finished = period.finished,
        speed = speedOf(period.totals),
        highlights = period.highlights,
        dayTimes = dayTimes,
        parts = if (isYear) Month.entries.map { byMonth[it] ?: 0 } else (0 until ofDays).map { dayTimes[first.toEpochDay() + it] ?: 0 },
        byWeekday = week().map { byWeekday[it] ?: 0 },
        words = period.totals.words,
        chars = period.totals.chars,
    )
}

/** The days of the week, starting where the reader's week starts. */
private fun week(): List<DayOfWeek> {
    val first = WeekFields.of(Locale.getDefault()).firstDayOfWeek
    return (0L until 7L).map { first.plus(it) }
}

/** The most days in a row among [days], counted from 1970. */
fun longestStreak(days: List<Long>): Int = longestRun(days).first

/** The most days in a row among [days], and the last of them. */
fun longestRun(days: List<Long>): Pair<Int, Long?> {
    var longest = 0
    var end: Long? = null
    var run = 0
    var last = Long.MIN_VALUE
    for (day in days.distinct().sorted()) {
        run = if (day == last + 1) run + 1 else 1
        if (run > longest) {
            longest = run
            end = day
        }
        last = day
    }
    return longest to end
}

/** The pages of the look back, in order. */
private enum class Page { Opening, Time, Rhythm, Books, Finished, Pace, Kept, Summary }

private fun pages(review: Review): List<Page> = buildList {
    add(Page.Opening)
    add(Page.Time)
    if (review.days >= 2) add(Page.Rhythm)
    if (review.books.isNotEmpty()) add(Page.Books)
    if (review.finished.isNotEmpty()) add(Page.Finished)
    if (review.speed != null) add(Page.Pace)
    if (review.highlights > 0) add(Page.Kept)
    add(Page.Summary)
}

/** Cream on deep, warm colors, like book cloth: each page has its own. */
private val STORY_INK = Color(0xFFFFF4E6)
private val GOLD = Color(0xFFF0BE6A)
private val RUST = Color(0xFF8A3B22)
private val TEAL = Color(0xFF2E4F4B)
private val PLUM = Color(0xFF5A3049)
private val OLIVE = Color(0xFF4B5530)
private val NAVY = Color(0xFF33405A)
private val UMBER = Color(0xFF6E4527)
private val ESPRESSO = Color(0xFF2A211C)

private val PAGE_COLORS = mapOf(
    Page.Opening to ESPRESSO, Page.Time to RUST, Page.Rhythm to TEAL, Page.Books to UMBER,
    Page.Finished to PLUM, Page.Pace to NAVY, Page.Kept to OLIVE, Page.Summary to ESPRESSO,
)

/** The looks the picture can have besides the reader's own theme. */
private val STORY_LOOKS = listOf(RUST, ESPRESSO, TEAL, PLUM, NAVY, OLIVE)

private fun storyPalette(background: Color) = Palette(
    paper = background,
    surface = lerp(background, STORY_INK, 0.08f),
    ink = STORY_INK,
    muted = STORY_INK.copy(alpha = 0.74f),
    line = STORY_INK.copy(alpha = 0.18f),
    accent = GOLD,
    onAccent = Color(0xFF2A1A10),
    isDark = true,
)

private fun deeper(color: Color, by: Float = 0.38f) = lerp(color, Color.Black, by)

/** How long each page stays before the next, unless held. */
private const val PAGE_TIME = 7_000

/**
 * The look back, a page at a time like a story: pages move on by themselves,
 * holding pauses them, a touch on the right goes on and on the left goes back.
 * The last page is a picture to share.
 */
@Composable
fun ReviewScreen(review: Review, model: AppModel, onClose: () -> Unit) {
    BackHandler(onBack = onClose)
    val theme = palette
    val pages = remember(review) { pages(review) }
    val count = pages.size
    val pager = rememberPagerState { count }
    val scope = rememberCoroutineScope()
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    val context = LocalContext.current
    // Pages that move on by themselves are no good with a screen reader.
    val isTalking = remember { context.getSystemService(AccessibilityManager::class.java)?.isTouchExplorationEnabled == true }
    val kept by produceState<Pair<String, String>?>(null, review) {
        val zone = ZoneId.systemDefault()
        value = model.keptIn(review.first.atStartOfDay(zone).toInstant().toEpochMilli(), review.end.atStartOfDay(zone).toInstant().toEpochMilli())
            ?.let { (mark, book) -> mark.quote to shownTitle(book.title) }
    }

    // Light status bar icons on the dark pages, put back on leaving.
    val window = (context as? Activity)?.window
    DisposableEffect(window) {
        val bars = window?.let { WindowCompat.getInsetsController(it, it.decorView) }
        bars?.isAppearanceLightStatusBars = false
        bars?.isAppearanceLightNavigationBars = false
        onDispose {
            bars?.isAppearanceLightStatusBars = !theme.isDark
            bars?.isAppearanceLightNavigationBars = !theme.isDark
        }
    }

    var isHeld by remember { mutableStateOf(false) }
    val progress = remember { Animatable(0f) }
    var progressOf by remember { mutableIntStateOf(-1) }
    LaunchedEffect(pager.settledPage, isHeld) {
        val page = pager.settledPage
        if (progressOf != page) {
            progress.snapTo(0f)
            progressOf = page
        }
        if (isHeld || isTalking || page == count - 1) return@LaunchedEffect
        progress.animateTo(1f, tween(((1f - progress.value) * PAGE_TIME).toInt(), easing = LinearEasing))
        pager.animateScrollToPage(page + 1)
    }

    val type = StoryType.Plain
    CompositionLocalProvider(LocalPalette provides storyPalette(ESPRESSO), LocalStoryType provides type) {
        Box(Modifier.fillMaxSize().background(ESPRESSO)) {
            HorizontalPager(
                pager,
                Modifier.fillMaxSize().pointerInput(count) {
                    detectTapGestures(
                        onPress = {
                            isHeld = true
                            tryAwaitRelease()
                            isHeld = false
                        },
                        // Holding only pauses.
                        onLongPress = {},
                        onTap = { at ->
                            val next = if (at.x < size.width / 3) pager.currentPage - 1 else pager.currentPage + 1
                            if (next in 0 until count) scope.launch { pager.animateScrollToPage(next) } else if (next >= count) onClose()
                        },
                    )
                },
            ) { index ->
                val page = pages[index]
                val isShown = pager.settledPage == index
                CompositionLocalProvider(LocalPalette provides storyPalette(PAGE_COLORS.getValue(page))) {
                    when (page) {
                        Page.Opening -> OpeningPage(review, model, isShown, insets)
                        Page.Time -> TimePage(review, isShown, insets)
                        Page.Rhythm -> RhythmPage(review, isShown, insets)
                        Page.Books -> BooksPage(review, model, isShown, insets)
                        Page.Finished -> FinishedPage(review, model, isShown, insets)
                        Page.Pace -> PacePage(review.speed!!, isShown, insets)
                        Page.Kept -> KeptPage(review, kept, isShown, insets)
                        Page.Summary -> SummaryPage(review, model, theme, isShown, insets) { scope.launch { pager.scrollToPage(0) } }
                    }
                }
            }
            // How far along, as a story shows it.
            val colors = palette
            DrawArea(Modifier.fillMaxWidth().padding(insets).padding(start = 20.dp, end = 72.dp, top = 22.dp).height(3.dp)) {
                val gap = 5.dp.toPx()
                val part = (size.width - gap * (count - 1)) / count
                val y = size.height / 2
                for (i in 0 until count) {
                    val x = i * (part + gap)
                    drawLine(colors.line, Offset(x, y), Offset(x + part, y), size.height, StrokeCap.Round)
                    val filled = when {
                        i < pager.currentPage -> 1f
                        i > pager.currentPage -> 0f
                        i == count - 1 -> 1f
                        progressOf == i -> progress.value
                        else -> 0f
                    }
                    if (filled > 0f) drawLine(colors.ink, Offset(x, y), Offset(x + part * filled, y), size.height, StrokeCap.Round)
                }
            }
            IconButton("Close", Modifier.align(Alignment.TopEnd).padding(insets).padding(end = 8.dp), onClick = onClose, draw = CloseIcon)
        }
    }
}

/** A value that goes from 0 to 1 once, when the page is first shown. */
@Composable
private fun appear(isShown: Boolean, delay: Int = 0, millis: Int = 700): Float {
    val value = remember { Animatable(0f) }
    LaunchedEffect(isShown) { if (isShown) value.animateTo(1f, tween(millis, delay, FastOutSlowInEasing)) }
    return value.value
}

/** [target], counted up from nothing when the page is shown. */
@Composable
private fun countUp(target: Long, isShown: Boolean, delay: Int = 150, millis: Int = 1_400): Long =
    (target * appear(isShown, delay, millis)).roundToLong()

/** Rises into place as [value] goes to 1. */
private fun Modifier.rise(value: Float, by: Dp = 24.dp) = graphicsLayer {
    alpha = value
    translationY = (1f - value) * by.toPx()
}

/** The look back's type: serif for what is large, sans for small words. */
class StoryType private constructor() {
    /** For pictures drawn on a canvas. */
    val heavyFace: Typeface = Typeface.SERIF
    val bookFace: Typeface = Typeface.SERIF
    val italicFace: Typeface = Typeface.SERIF
    val sansFace: Typeface = Typeface.SANS_SERIF
    val sansBoldFace: Typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)

    val big = TextStyle(fontFamily = FontFamily.Serif, fontSize = 76.sp, lineHeight = 80.sp, letterSpacing = (-1).sp)
    val large = TextStyle(fontFamily = FontFamily.Serif, fontSize = 44.sp, lineHeight = 50.sp, letterSpacing = (-0.5).sp)
    val number = TextStyle(fontFamily = FontFamily.Serif, fontSize = 22.sp, lineHeight = 26.sp)
    val label = TextStyle(fontSize = 12.sp, lineHeight = 16.sp, letterSpacing = 2.4.sp, fontWeight = FontWeight.Medium)
    /** What a number means, said under it. */
    val say = Type.title
    val quote = TextStyle(fontFamily = FontFamily.Serif, fontSize = 27.sp, lineHeight = 37.sp)
    val body = Type.body
    val strong = Type.label
    val small = Type.small

    companion object {
        val Plain = StoryType()
    }
}

private val LocalStoryType = staticCompositionLocalOf<StoryType> { error("no story type") }
private val story: StoryType @Composable get() = LocalStoryType.current

@Composable
private fun Label(text: String, modifier: Modifier = Modifier) =
    Words(text.uppercase(), story.label, modifier.semantics { heading() }, GOLD)

/** A page's colors, a little deeper toward the foot, with its words over them. */
@Composable
private fun PageFrame(
    insets: PaddingValues,
    arrangement: Arrangement.Vertical = Arrangement.Center,
    behind: @Composable BoxScope.() -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    val color = palette.paper
    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(color, deeper(color))))) {
        behind()
        Column(
            Modifier.fillMaxSize().padding(insets).padding(start = 32.dp, end = 32.dp, top = 64.dp, bottom = 40.dp),
            arrangement,
            content = content,
        )
    }
}

@Composable
private fun OpeningPage(review: Review, model: AppModel, isShown: Boolean, insets: PaddingValues) {
    val shelf = remember(review) { (review.books + review.finished).distinctBy { it.id } }
    val color = palette.paper
    PageFrame(
        insets,
        Arrangement.Bottom,
        behind = {
            if (shelf.isNotEmpty()) CoverWall(shelf, model)
            Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to color.copy(alpha = 0.35f), 0.45f to color.copy(alpha = 0.8f), 0.8f to color)))
        },
    ) {
        val name = appear(isShown, 100, 900)
        val more = appear(isShown, 600, 700)
        Label(if (review.isYear) "Your year in reading" else "Your month in reading", Modifier.rise(name))
        Words(
            review.name,
            if (review.isYear) story.big.copy(fontSize = 120.sp, lineHeight = 124.sp) else story.big,
            Modifier.padding(top = 8.dp).graphicsLayer {
                alpha = name
                val scale = 0.9f + 0.1f * name
                scaleX = scale
                scaleY = scale
                transformOrigin = androidx.compose.ui.graphics.TransformOrigin(0f, 1f)
            },
        )
        val books = review.books.size
        Words(
            listOf(if (books == 1) "1 book" else "$books books", duration(review.seconds), if (review.days == 1) "1 day" else "${review.days} days").joinToString("  ·  "),
            story.say,
            Modifier.padding(top = 12.dp).rise(more),
            palette.muted,
        )
        val pulse = rememberInfiniteTransition("pulse").animateFloat(0.45f, 1f, infiniteRepeatable(tween(1_100), RepeatMode.Reverse), "pulse")
        Words("Touch to begin", story.small, Modifier.padding(top = 40.dp).graphicsLayer { alpha = more * pulse.value }, palette.muted)
    }
}

/** The covers read, drifting slowly up and down in tilted columns. */
@Composable
private fun CoverWall(books: List<BookTime>, model: AppModel) {
    val drift = rememberInfiniteTransition("drift").animateFloat(0f, 1f, infiniteRepeatable(tween(16_000, easing = LinearEasing), RepeatMode.Reverse), "drift")
    val columns = 4
    val reach = with(LocalDensity.current) { 120.dp.toPx() }
    Box(Modifier.fillMaxSize().clipToBounds(), Alignment.Center) {
        Row(
            Modifier.requiredWidth(600.dp).fillMaxHeight().graphicsLayer { rotationZ = -12f },
            Arrangement.spacedBy(14.dp),
            Alignment.CenterVertically,
        ) {
            for (column in 0 until columns) {
                Column(
                    Modifier.weight(1f).requiredHeight(1_400.dp).graphicsLayer {
                        translationY = (drift.value - 0.5f) * reach * if (column % 2 == 0) 1f else -1f
                    },
                    Arrangement.spacedBy(14.dp),
                ) {
                    for (row in 0 until 7) {
                        val book = books[(row * columns + column + row) % books.size]
                        CoverOf(book.id, book.title, model, 140.dp, Modifier.fillMaxWidth())
                    }
                }
            }
        }
    }
}

@Composable
private fun TimePage(review: Review, isShown: Boolean, insets: PaddingValues) {
    PageFrame(insets) {
        val text = appear(isShown, 400)
        Label("Time spent reading")
        Words(duration(countUp(review.seconds, isShown)), story.big, Modifier.padding(top = 10.dp))
        val each = if (review.days > 1) ", ${duration(review.seconds / review.days)} on each" else ""
        Words("on ${review.days} of ${review.ofDays} days$each", story.say, Modifier.padding(top = 10.dp).rise(text), palette.muted)
        Spacer(Modifier.height(40.dp))
        Bars(review.parts, partLabels(review), isShown, Modifier.fillMaxWidth(), 160.dp)
        val notes = listOfNotNull(
            review.month?.let { "${it.getDisplayName(NameStyle.FULL_STANDALONE, Locale.getDefault())} was the busiest month." },
            review.busiest?.takeIf { review.days > 1 }?.let { (day, seconds) -> "The most in one day: ${duration(seconds)}, on ${shortDate(day)}." },
            wordsRead(review),
        )
        val later = appear(isShown, 1_400)
        for (note in notes) Words(note, story.body, Modifier.padding(top = 14.dp).rise(later), palette.ink)
    }
}

/** Month initials for a year, a few day numbers for a month. */
private fun partLabels(review: Review): List<String?> =
    if (review.isYear) Month.entries.map { it.getDisplayName(NameStyle.NARROW_STANDALONE, Locale.getDefault()) }
    else List(review.ofDays) { day -> if (day % 7 == 0) "${day + 1}" else null }

/** "About 23,400 words, as long as a short novel." */
private fun wordsRead(review: Review): String? {
    if (review.chars > review.words) return if (review.chars >= 1_000) "About ${"%,d".format(review.chars)} characters." else null
    if (review.words < 1_000) return null
    val novels = review.words / NOVEL_WORDS.toDouble()
    val like = when {
        novels >= 1.5 -> ", as long as ${novels.roundToLong()} novels"
        novels >= 0.8 -> ", about one novel"
        novels >= 0.3 -> ", as long as a short novel"
        else -> ""
    }
    return "About ${"%,d".format(review.words)} words$like."
}

private const val NOVEL_WORDS = 90_000

/** Bars that grow from the left, the tallest in gold. */
@Composable
private fun Bars(values: List<Long>, labels: List<String?>, isShown: Boolean, modifier: Modifier, height: Dp) {
    val grow = appear(isShown, 300, 1_500)
    val colors = palette
    Column(modifier) {
        DrawArea(Modifier.fillMaxWidth().height(height)) {
            val most = values.maxOrNull()?.takeIf { it > 0 } ?: return@DrawArea
            val slot = size.width / values.size
            val width = min(slot * 0.62f, 26.dp.toPx())
            val top = values.indexOf(most)
            values.forEachIndexed { i, value ->
                val at = FastOutSlowInEasing.transform((grow * 1.6f - i.toFloat() / values.size * 0.6f).coerceIn(0f, 1f))
                val full = if (value > 0) max(size.height * value / most, width) else width
                val tall = max(full * at, if (at > 0f) width * at else 0f)
                val x = slot * i + (slot - width) / 2
                val color = when {
                    i == top -> GOLD
                    value > 0 -> colors.ink.copy(alpha = 0.6f)
                    else -> colors.ink.copy(alpha = 0.14f)
                }
                drawRoundRect(color, Offset(x, size.height - tall), Size(width, tall), CornerRadius(width / 2))
            }
        }
        if (labels.any { it != null }) {
            Row(Modifier.fillMaxWidth().padding(top = 8.dp)) {
                for (label in labels) {
                    Box(Modifier.weight(1f), Alignment.Center) {
                        if (label != null) Words(label, story.small, Modifier.wrapContentWidth(unbounded = true), colors.muted, maxLines = 1)
                    }
                }
            }
        }
    }
}

@Composable
private fun RhythmPage(review: Review, isShown: Boolean, insets: PaddingValues) {
    PageFrame(insets) {
        Label("Your rhythm")
        val streak = countUp(review.streak.toLong(), isShown, millis = 1_000)
        Words(if (review.streak == 1) "1 day" else "$streak days", story.big, Modifier.padding(top = 10.dp))
        Words(if (review.streak > 1) "in a row, your longest run, in gold below" else "read here and there", story.say, Modifier.padding(top = 10.dp).rise(appear(isShown, 400)), palette.muted)
        Spacer(Modifier.height(32.dp))
        Calendar(review, isShown)
        val share = (review.days * 100 + review.ofDays / 2) / review.ofDays
        Facts(
            listOfNotNull(
                "${review.days}" to if (review.days == 1) "day read" else "days read",
                "${share.coerceAtLeast(1)}%" to if (review.isYear) "of the year" else "of the month",
                review.busiest?.let { (day, _) -> day.format(java.time.format.DateTimeFormatter.ofPattern("MMM d", Locale.getDefault())) to "the busiest day" },
            ),
            Modifier.padding(top = 28.dp).rise(appear(isShown, 1_000)),
        )
        if (review.weekday != null) {
            val later = appear(isShown, 1_400)
            Spacer(Modifier.height(36.dp))
            Words(
                review.weekday.getDisplayName(NameStyle.FULL_STANDALONE, Locale.getDefault()) + "s are your reading days.",
                story.say,
                Modifier.rise(later),
            )
            Bars(
                review.byWeekday,
                week().map { it.getDisplayName(NameStyle.NARROW_STANDALONE, Locale.getDefault()) },
                isShown,
                Modifier.fillMaxWidth().padding(top = 16.dp).rise(later),
                72.dp,
            )
        }
    }
}

/** Every day of the review as a square, read days lit, the longest run in gold. */
@Composable
private fun Calendar(review: Review, isShown: Boolean) {
    val sweep = appear(isShown, 200, 1_600)
    val colors = palette
    val lead = week().indexOf(review.first.dayOfWeek)
    val weeks = (lead + review.ofDays + 6) / 7
    if (review.isYear) {
        // A year on its side in two halves, weeks across, so the days are big enough to see.
        val half = (weeks + 1) / 2
        for ((from, months) in listOf(0 to listOf(Month.JANUARY, Month.APRIL, Month.JUNE), half to listOf(Month.JULY, Month.OCTOBER, Month.DECEMBER))) {
            Days(review, sweep, from * 7 until min(weeks, from + half) * 7, half, true, Modifier.padding(top = if (from == 0) 0.dp else 14.dp))
            Row(Modifier.fillMaxWidth().padding(top = 6.dp), Arrangement.SpaceBetween) {
                for (month in months) Words(month.getDisplayName(NameStyle.SHORT_STANDALONE, Locale.getDefault()), story.small, color = colors.muted)
            }
        }
    } else {
        Row(Modifier.fillMaxWidth().padding(bottom = 6.dp)) {
            for (day in week()) Box(Modifier.weight(1f), Alignment.Center) {
                Words(day.getDisplayName(NameStyle.NARROW_STANDALONE, Locale.getDefault()), story.small, color = colors.muted)
            }
        }
        Days(review, sweep, 0 until weeks * 7, 7, false, Modifier)
    }
}

/**
 * The days at [places], counted from the start of the week the first day is in, as
 * squares [across] wide: weeks across when [weeksAcross], else days of the week.
 */
@Composable
private fun Days(review: Review, sweep: Float, places: IntRange, across: Int, weeksAcross: Boolean, modifier: Modifier) {
    val colors = palette
    val start = review.first.toEpochDay()
    val lead = week().indexOf(review.first.dayOfWeek)
    val most = review.dayTimes.values.maxOrNull()?.toFloat() ?: 1f
    val runEnd = review.streakEnd
    val runStart = runEnd?.minus(review.streak - 1)
    val count = places.last - places.first + 1
    val down = if (weeksAcross) 7 else (count + 6) / 7
    val total = (lead + review.ofDays).toFloat()
    DrawArea(modifier.fillMaxWidth().aspectRatio(across / down.toFloat())) {
        val cell = size.width / across
        val gap = cell * 0.16f
        for (place in places) {
            val i = place - lead
            if (i < 0 || i >= review.ofDays) continue
            val at = place - places.first
            val column = if (weeksAcross) at / 7 else at % 7
            val row = if (weeksAcross) at % 7 else at / 7
            val day = start + i
            val seconds = review.dayTimes[day] ?: 0
            val shown = ((sweep * 1.3f - place / total) / 0.3f).coerceIn(0f, 1f)
            if (shown <= 0f) continue
            val inRun = runStart != null && review.streak > 1 && day in runStart..runEnd
            val color = when {
                inRun -> GOLD
                seconds > 0 -> colors.ink.copy(alpha = 0.35f + 0.65f * sqrt(seconds / most))
                else -> colors.ink.copy(alpha = 0.1f)
            }
            drawRoundRect(
                color.copy(alpha = color.alpha * shown),
                Offset(column * cell + gap / 2, row * cell + gap / 2),
                Size(cell - gap, cell - gap),
                CornerRadius((cell - gap) * 0.28f),
            )
        }
    }
}

/** A few numbers side by side, each with what it counts. */
@Composable
private fun Facts(facts: List<Pair<String, String>>, modifier: Modifier) {
    Row(modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
        for ((number, meaning) in facts) {
            Column(Modifier.weight(1f).clip(RoundedCornerShape(14.dp)).background(palette.ink.copy(alpha = 0.08f)).padding(14.dp)) {
                Words(number, story.number.copy(fontSize = 26.sp, lineHeight = 30.sp), maxLines = 1)
                Words(meaning, story.small, Modifier.padding(top = 4.dp), palette.muted, maxLines = 2)
            }
        }
    }
}

@Composable
private fun BooksPage(review: Review, model: AppModel, isShown: Boolean, insets: PaddingValues) {
    val top = review.books.first()
    val color = palette.paper
    PageFrame(
        insets,
        behind = {
            // The most read book's cover, large and soft, behind it all.
            Box(Modifier.fillMaxSize().clipToBounds(), Alignment.Center) {
                CoverOf(top.id, top.title, model, 240.dp, Modifier.requiredHeight(1_100.dp).blur(40.dp).graphicsLayer { alpha = 0.7f })
            }
            Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(color.copy(alpha = 0.78f), deeper(color).copy(alpha = 0.94f)))))
        },
    ) {
        Label("Read the most")
        val first = appear(isShown, 100, 800)
        Row(Modifier.padding(top = 20.dp).rise(first), verticalAlignment = Alignment.CenterVertically) {
            CoverOf(
                top.id, top.title, model, 120.dp,
                Modifier.width(120.dp).graphicsLayer {
                    rotationZ = -4f * first
                    scaleX = 0.85f + 0.15f * first
                    scaleY = 0.85f + 0.15f * first
                },
            )
            Column(Modifier.padding(start = 20.dp)) {
                Words(shownTitle(top.title), story.large.copy(fontSize = 30.sp, lineHeight = 34.sp), maxLines = 4)
                if (top.author.isNotBlank()) Words(top.author, story.body, Modifier.padding(top = 6.dp), palette.muted, maxLines = 1)
                Words(duration(countUp(top.seconds, isShown, 400)), story.say, Modifier.padding(top = 10.dp), GOLD)
            }
        }
        val share = (top.seconds * 100 / review.seconds.coerceAtLeast(1)).coerceAtMost(100)
        if (review.books.size > 1) {
            Words("$share% of all your reading", story.body, Modifier.padding(top = 16.dp).rise(appear(isShown, 500)), palette.muted)
        }
        val rest = review.books.drop(1).take(4)
        if (rest.isNotEmpty()) {
            Spacer(Modifier.height(36.dp))
            rest.forEachIndexed { i, book ->
                val shown = appear(isShown, 700 + i * 160, 600)
                Row(
                    Modifier.fillMaxWidth().padding(vertical = 8.dp).graphicsLayer {
                        alpha = shown
                        translationX = (1f - shown) * 80.dp.toPx()
                    },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Words("${i + 2}", story.number, Modifier.width(30.dp), GOLD)
                    CoverOf(book.id, book.title, model, 40.dp, Modifier.width(40.dp))
                    Column(Modifier.weight(1f).padding(start = 14.dp, end = 12.dp)) {
                        Words(shownTitle(book.title), story.strong, maxLines = 1)
                        val ink = palette.ink
                        DrawArea(Modifier.fillMaxWidth().padding(top = 8.dp).height(4.dp)) {
                            drawLine(ink.copy(alpha = 0.16f), Offset(0f, 2.dp.toPx()), Offset(size.width, 2.dp.toPx()), size.height, StrokeCap.Round)
                            val reach = size.width * book.seconds / top.seconds.toFloat() * shown
                            drawLine(GOLD, Offset(0f, 2.dp.toPx()), Offset(max(reach, 1f), 2.dp.toPx()), size.height, StrokeCap.Round)
                        }
                    }
                    Words(duration(book.seconds), story.small, color = palette.muted)
                }
            }
        }
    }
}

@Composable
private fun FinishedPage(review: Review, model: AppModel, isShown: Boolean, insets: PaddingValues) {
    val books = review.finished
    Box {
        PageFrame(insets) {
            Label("Finished")
            val count = countUp(books.size.toLong(), isShown, millis = 900)
            Words(if (books.size == 1) "1 book" else "$count books", story.big, Modifier.padding(top = 10.dp))
            Words("from the first page to the last", story.say, Modifier.padding(top = 10.dp).rise(appear(isShown, 300)), palette.muted)
            Spacer(Modifier.height(36.dp))
            // The covers dealt out like a hand of cards.
            val dealt = books.takeLast(7)
            val spread = if (dealt.size > 1) min(62f, 220f / (dealt.size - 1)) else 0f
            Box(Modifier.fillMaxWidth().height(230.dp), Alignment.Center) {
                val middle = (dealt.size - 1) / 2f
                dealt.forEachIndexed { i, book ->
                    val shown = appear(isShown, 250 + i * 130, 750)
                    val off = i - middle
                    CoverOf(
                        book.id, book.title, model, 120.dp,
                        Modifier.width(120.dp).graphicsLayer {
                            alpha = shown
                            translationX = off * spread.dp.toPx() * shown
                            translationY = (1f - shown) * 400.dp.toPx() + abs(off) * 8.dp.toPx()
                            rotationZ = off * 7f * shown
                        },
                    )
                }
            }
            val later = appear(isShown, 1_300)
            val last = books.last()
            val line = if (books.size == 1) "${shownTitle(last.title)}, finished on ${shortDate(finishedOn(last))}."
            else "The last was ${shownTitle(last.title)}, on ${shortDate(finishedOn(last))}."
            Words(line, story.body, Modifier.padding(top = 32.dp).rise(later))
        }
        Confetti(isShown, 500)
    }
}

@Composable
private fun PacePage(speed: Speed, isShown: Boolean, insets: PaddingValues) {
    PageFrame(insets) {
        Label("Your pace")
        Spacer(Modifier.height(28.dp))
        Gauge(speed, isShown)
        Row(Modifier.fillMaxWidth().padding(top = 8.dp), Arrangement.SpaceBetween) {
            Words("slower", story.small, color = palette.muted)
            Words("faster", story.small, color = palette.muted)
        }
        Column(Modifier.fillMaxWidth().padding(top = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Words("${countUp(speed.perMinute, isShown, 200, 1_600)}", story.big)
            Words(speed.unit, story.say, color = palette.muted)
        }
        val later = appear(isShown, 1_500)
        val isWords = speed.fast < 600
        val book = if (isWords) NOVEL_WORDS else NOVEL_CHARS
        Words(
            "At this pace, a ${if (isWords) "novel" else "long novel"} takes about ${duration(book * 60L / speed.perMinute.coerceAtLeast(1))}.",
            story.say,
            Modifier.padding(top = 36.dp).rise(later),
        )
        if (isWords) Words("Most grown-ups read about 240 words a minute.", story.body, Modifier.padding(top = 10.dp).rise(later), palette.muted)
    }
}

private const val NOVEL_CHARS = 200_000

/** Half a dial, with the reader's speed between slow and fast. */
@Composable
private fun Gauge(speed: Speed, isShown: Boolean) {
    val swing = appear(isShown, 200, 1_600)
    val colors = palette
    val at = ((speed.perMinute - speed.slow).toFloat() / (speed.fast - speed.slow)).coerceIn(0.03f, 0.97f) * swing
    DrawArea(Modifier.fillMaxWidth().aspectRatio(2f)) {
        val stroke = 16.dp.toPx()
        val radius = min(size.width / 2, size.height) - stroke
        val center = Offset(size.width / 2, size.height - stroke / 2)
        val box = Size(radius * 2, radius * 2)
        val corner = center - Offset(radius, radius)
        drawArc(colors.ink.copy(alpha = 0.14f), 180f, 180f, false, corner, box, style = Stroke(stroke, cap = StrokeCap.Round))
        drawArc(GOLD, 180f, 180f * at, false, corner, box, style = Stroke(stroke, cap = StrokeCap.Round))
        // Ticks every tenth of the way.
        for (i in 0..10) {
            val angle = PI * (1 - i / 10.0)
            val outer = radius - stroke * 1.2f
            val inner = outer - if (i % 5 == 0) 14.dp.toPx() else 7.dp.toPx()
            drawLine(
                colors.ink.copy(alpha = 0.35f),
                center + Offset((cos(angle) * inner).toFloat(), -(sin(angle) * inner).toFloat()),
                center + Offset((cos(angle) * outer).toFloat(), -(sin(angle) * outer).toFloat()),
                2.dp.toPx(), StrokeCap.Round,
            )
        }
        val angle = PI * (1 - at)
        val needle = radius - stroke * 2.4f
        drawLine(colors.ink, center, center + Offset((cos(angle) * needle).toFloat(), -(sin(angle) * needle).toFloat()), 4.dp.toPx(), StrokeCap.Round)
        drawCircle(colors.ink, 8.dp.toPx(), center)
    }
}

@Composable
private fun KeptPage(review: Review, kept: Pair<String, String>?, isShown: Boolean, insets: PaddingValues) {
    PageFrame(insets) {
        val first = appear(isShown, 100, 900)
        if (kept != null) {
            Label("A line you kept")
            Words("“", story.big.copy(fontSize = 120.sp, lineHeight = 120.sp, fontWeight = FontWeight.Bold), Modifier.padding(top = 8.dp).rise(first), GOLD)
            val quote = remember(kept) { shortened(kept.first).take(360) }
            Words(
                quote,
                if (quote.length > 200) story.quote.copy(fontSize = 22.sp, lineHeight = 31.sp) else story.quote,
                Modifier.rise(first, 40.dp),
                maxLines = 10,
            )
            Words(kept.second, story.say.copy(fontStyle = FontStyle.Italic), Modifier.padding(top = 20.dp).rise(appear(isShown, 700)), palette.muted, maxLines = 2)
            val count = review.highlights
            Words(
                if (count == 1L) "The one passage you highlighted." else "One of the $count passages you highlighted.",
                story.body,
                Modifier.padding(top = 36.dp).rise(appear(isShown, 1_100)),
                GOLD,
            )
        } else {
            Label("Kept")
            Words("${countUp(review.highlights, isShown)}", story.big, Modifier.padding(top = 10.dp))
            Words(if (review.highlights == 1L) "passage highlighted" else "passages highlighted", story.say, Modifier.padding(top = 10.dp).rise(first), palette.muted)
        }
    }
}

/** The last page: the whole look back as one picture, to keep or send. */
@Composable
private fun SummaryPage(review: Review, model: AppModel, theme: Palette, isShown: Boolean, insets: PaddingValues, onAgain: () -> Unit) {
    val context = LocalContext.current
    val looks = remember(theme) { STORY_LOOKS.map(::storyPalette) + theme }
    var look by remember { mutableStateOf(looks.first()) }
    val card by produceState<Bitmap?>(null, review, look) {
        val ids = (review.books + review.finished).distinctBy { it.id }.take(5).map { it.id }
        val covers = ids.associateWith { model.covers.load(it, 320) }
        value = withContext(Dispatchers.Default) { reviewCard(review, look, covers, StoryType.Plain) }
    }
    val shown = appear(isShown, 0, 600)
    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(ESPRESSO, deeper(ESPRESSO))))) {
        Column(
            Modifier.fillMaxSize().padding(insets).padding(start = 24.dp, end = 24.dp, top = 60.dp, bottom = 12.dp),
            Arrangement.spacedBy(12.dp),
            Alignment.CenterHorizontally,
        ) {
            Words(if (review.isYear) "That was ${review.name}" else "That was ${review.name}", story.say, Modifier.rise(shown), palette.muted)
            Box(
                Modifier.weight(1f).aspectRatio(STORY_WIDTH / STORY_HEIGHT.toFloat()).graphicsLayer {
                    alpha = shown
                    val scale = 0.92f + 0.08f * shown
                    scaleX = scale
                    scaleY = scale
                    rotationZ = -2f * (1f - shown)
                }.clip(RoundedCornerShape(18.dp)).background(look.paper),
            ) {
                card?.let { Image(remember(it) { it.asImageBitmap() }, "${review.name} in reading, as a picture", Modifier.fillMaxSize()) }
            }
            Row(Modifier.sideways(), Arrangement.spacedBy(2.dp)) {
                for (choice in looks) Swatch(choice, choice == look) { look = choice }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                PrimaryButton("Share") { card?.let { sharePicture(context, it, "reading") } }
                TextButton("Watch again", onClick = onAgain)
            }
            Words("Only the picture leaves the phone, and only to the app you choose.", story.small, color = palette.muted, align = TextAlign.Center)
        }
        Confetti(isShown, 250)
    }
}

/** One piece of paper thrown up at the end. */
private class Scrap(seed: Int) {
    private val random = Random(seed)
    val fromLeft = seed % 2 == 0
    val speedX = 0.18f + random.nextFloat() * 0.42f
    val speedY = 1.05f + random.nextFloat() * 0.75f
    val spin = random.nextFloat() * 720f - 360f
    val flutter = 6f + random.nextFloat() * 8f
    val width = 6f + random.nextFloat() * 5f
    val height = 10f + random.nextFloat() * 8f
    val drag = 0.6f + random.nextFloat() * 0.5f
    val color = CONFETTI[random.nextInt(CONFETTI.size)]
}

private val CONFETTI = listOf(GOLD, STORY_INK, Color(0xFFE59A8C), Color(0xFFA9C08A), Color(0xFF9CC1D6), Color(0xFFE07A4F))
private const val CONFETTI_TIME = 3_400

/** Paper thrown up from both lower corners once, when [isShown] first. */
@Composable
private fun BoxScope.Confetti(isShown: Boolean, delay: Int) {
    val time = remember { Animatable(0f) }
    LaunchedEffect(isShown) { if (isShown && time.value == 0f) time.animateTo(1f, tween(CONFETTI_TIME, delay, LinearEasing)) }
    val pieces = remember { List(150) { Scrap(it) } }
    if (time.value == 0f || time.value == 1f) return
    DrawArea(Modifier.matchParentSize()) {
        val t = time.value * CONFETTI_TIME / 1_000f
        val fade = ((1f - time.value) / 0.25f).coerceIn(0f, 1f)
        val unit = size.height
        for (piece in pieces) {
            // Up fast, then slowed by the air and falling gently.
            val rise = piece.speedY * (1f - kotlin.math.exp(-t / piece.drag)) * piece.drag
            val fall = 0.16f * t * t
            val y = size.height * 1.02f - (rise - fall) * unit
            val across = piece.speedX * (1f - kotlin.math.exp(-t / piece.drag)) * piece.drag * unit
            val x = if (piece.fromLeft) across else size.width - across
            if (y > size.height * 1.1f) continue
            val turn = abs(cos(t * piece.flutter))
            rotate(piece.spin * t, Offset(x, y)) {
                drawRect(
                    piece.color.copy(alpha = fade),
                    Offset(x - piece.width.dp.toPx() / 2, y - piece.height.dp.toPx() * turn / 2),
                    Size(piece.width.dp.toPx(), max(piece.height.dp.toPx() * turn, 1f)),
                )
            }
        }
    }
}

private const val STORY_WIDTH = 1080
private const val STORY_HEIGHT = 1920

/** The look back as a tall picture, the size of a story. */
fun reviewCard(review: Review, colors: Palette, covers: Map<Long, Bitmap?>, type: StoryType): Bitmap {
    val bitmap = Bitmap.createBitmap(STORY_WIDTH, STORY_HEIGHT, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(bitmap)
    val wide = STORY_WIDTH.toFloat()
    val tall = STORY_HEIGHT.toFloat()
    canvas.drawRect(
        0f, 0f, wide, tall,
        Paint().apply { shader = LinearGradient(0f, 0f, 0f, tall, colors.paper.toArgb(), deeper(colors.paper, if (colors.isDark) 0.38f else 0.07f).toArgb(), Shader.TileMode.CLAMP) },
    )
    val margin = 96f
    val width = wide - 2 * margin
    fun paint(size: Float, color: Int, face: Typeface = type.heavyFace, spacing: Float = 0f) = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = face
        textSize = size
        letterSpacing = spacing
        this.color = color
    }
    val ink = colors.ink.toArgb()
    val muted = colors.muted.toArgb()
    val accent = colors.accent.toArgb()

    // The books, fanned out like a hand of cards.
    val shelf = (review.books + review.finished).distinctBy { it.id }.take(5)
    var y = 250f
    if (shelf.isNotEmpty()) {
        val w = 250f
        val h = 370f
        val middle = (shelf.size - 1) / 2f
        val shadow = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = colors.paper.toArgb()
            setShadowLayer(34f, 0f, 16f, 0x66000000)
        }
        // The outer ones first, so the middle lies on top.
        for (i in shelf.indices.sortedByDescending { abs(it - middle) }) {
            val off = i - middle
            canvas.save()
            canvas.translate(wide / 2 + off * 160f, 380f + abs(off) * 24f)
            canvas.rotate(off * 8f)
            val area = RectF(-w / 2, -h / 2, w / 2, h / 2)
            canvas.drawRoundRect(area, 12f, 12f, shadow)
            drawCover(canvas, covers[shelf[i].id], shelf[i].title, area)
            canvas.restore()
        }
        y = 720f
    }

    canvas.drawText(review.name.uppercase(), margin, y, paint(38f, accent, type.sansBoldFace, 0.2f))
    canvas.drawText("in Reading", margin, y + 124f, paint(124f, ink, type.italicFace))

    // Four numbers, two by two.
    val stats = listOf(
        shortTime(review.seconds) to "read",
        "${review.days}" to if (review.days == 1) "day with reading" else "days with reading",
        "${review.finished.size}" to if (review.finished.size == 1) "book finished" else "books finished",
        "${review.streak}" to if (review.streak == 1) "day in a row" else "days in a row",
    )
    stats.forEachIndexed { i, (number, label) ->
        val x = margin + (i % 2) * width / 2
        val top = y + 300f + (i / 2) * 210f
        canvas.drawText(number, x, top, paint(96f, ink))
        canvas.drawText(label, x, top + 54f, paint(32f, muted, type.sansFace))
    }

    // The reading over the months, or the days.
    val chart = y + 620f
    val chartHeight = 170f
    val most = review.parts.maxOrNull() ?: 0
    if (most > 0) {
        val slot = width / review.parts.size
        val barWidth = min(slot * 0.62f, 44f)
        val busiest = review.parts.indexOf(most)
        val bar = Paint(Paint.ANTI_ALIAS_FLAG)
        val labels = partLabels(review)
        val labelPaint = paint(26f, muted, type.sansFace).apply { textAlign = Paint.Align.CENTER }
        review.parts.forEachIndexed { i, value ->
            val h = if (value > 0) max(chartHeight * value / most, barWidth) else barWidth
            val x = margin + slot * i + (slot - barWidth) / 2
            bar.color = when {
                i == busiest -> accent
                value > 0 -> colors.ink.copy(alpha = 0.55f).toArgb()
                else -> colors.ink.copy(alpha = 0.13f).toArgb()
            }
            canvas.drawRoundRect(RectF(x, chart + chartHeight - h, x + barWidth, chart + chartHeight), barWidth / 2, barWidth / 2, bar)
            labels[i]?.let { canvas.drawText(it, x + barWidth / 2, chart + chartHeight + 44f, labelPaint) }
        }
    }

    var line = chart + chartHeight + 140f
    review.books.firstOrNull()?.let { top ->
        canvas.drawText("Read the most", margin, line, paint(30f, muted, type.sansFace))
        val title = TextUtils.ellipsize(shownTitle(top.title), paint(48f, ink, type.bookFace), width, TextUtils.TruncateAt.END).toString()
        canvas.drawText(title, margin, line + 62f, paint(48f, ink, type.bookFace))
        line += 130f
    }
    val more = listOfNotNull(
        review.speed?.let { "${it.perMinute} ${it.unit}" },
        review.highlights.takeIf { it > 0 }?.let { if (it == 1L) "1 passage kept" else "$it passages kept" },
    )
    if (more.isNotEmpty() && line < tall - 120f) canvas.drawText(more.joinToString("  ·  "), margin, line, paint(32f, muted, type.sansFace))
    signature(canvas, colors)
    return bitmap
}

private const val CLOTH_INK = 0xFFFFF6E9.toInt()

private fun clothPaint(size: Float) = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
    textSize = size
    color = CLOTH_INK
    typeface = Typeface.SERIF
}

/** "23h 40m": short enough for a big number. */
private fun shortTime(seconds: Long): String {
    val minutes = (seconds + 30) / 60
    return if (minutes < 60) "${minutes}m" else if (minutes % 60 == 0L) "${minutes / 60}h" else "${minutes / 60}h ${minutes % 60}m"
}

/** A cover with round corners, or book cloth with the title, as on the shelf. */
private fun drawCover(canvas: Canvas, cover: Bitmap?, title: String, area: RectF) {
    val radius = 12f
    canvas.save()
    val clip = android.graphics.Path().apply { addRoundRect(area, radius, radius, android.graphics.Path.Direction.CW) }
    canvas.clipPath(clip)
    // Covers are decoded for the screen, where a software canvas cannot draw them.
    val image = if (cover?.config == Bitmap.Config.HARDWARE) cover.copy(Bitmap.Config.ARGB_8888, false) else cover
    if (image == null) {
        canvas.drawColor(CLOTH[(title.hashCode() and Int.MAX_VALUE) % CLOTH.size].toArgb())
        val name = shownTitle(title)
        if (area.width() < 150f) {
            // Too small for a title: its first letter, like a monogram.
            val letter = clothPaint(area.width() * 0.45f)
            val first = name.trimStart().take(1).uppercase()
            canvas.drawText(first, area.centerX() - letter.measureText(first) / 2, area.centerY() + letter.textSize / 3, letter)
        } else {
            val pad = area.width() * 0.1f
            val words = StaticLayout.Builder.obtain(name, 0, name.length, clothPaint(area.width() * 0.13f), (area.width() - 2 * pad).toInt())
                .setMaxLines(5).setEllipsize(TextUtils.TruncateAt.END).setAlignment(Layout.Alignment.ALIGN_NORMAL).build()
            canvas.translate(area.left + pad, area.top + pad)
            words.draw(canvas)
        }
    } else {
        // Filled, cut at the edges rather than stretched.
        val scale = maxOf(area.width() / image.width, area.height() / image.height)
        val w = image.width * scale
        val h = image.height * scale
        canvas.drawBitmap(image, null, RectF(area.centerX() - w / 2, area.centerY() - h / 2, area.centerX() + w / 2, area.centerY() + h / 2), Paint(Paint.FILTER_BITMAP_FLAG))
    }
    canvas.restore()
}
