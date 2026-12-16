package com.ryuk.recto.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ryuk.recto.core.BookTime
import com.ryuk.recto.core.Period
import com.ryuk.recto.data.Goals
import java.time.LocalDate
import java.time.YearMonth
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle
import java.time.temporal.WeekFields
import java.util.Locale
import com.ryuk.recto.core.Totals
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.layout.offset
import androidx.compose.ui.semantics.Role

/** Reading goals, speed, and each month and year in reading. */
@Composable
fun ReadingPage(model: AppModel, onClose: () -> Unit) {
    BackHandler(onBack = onClose)
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    val today = remember { LocalDate.now() }
    var settingGoals by rememberSaveable { mutableStateOf(false) }
    var reviewing by remember { mutableStateOf<Review?>(null) }
    val goals = model.settings.goals
    val weekStart = today.with(WeekFields.of(Locale.getDefault()).dayOfWeek(), 1)
    // Everything the top of the page needs: two weeks to compare, the goals back to the start of
    // the year, and a run of days in a row that may have begun last year.
    val earliest = minOf(today.withDayOfYear(1), weekStart, today.minusDays(STREAK_DAYS))
    // All of the top of the page is loaded before it shows, so nothing moves in after it.
    // The last load shows at once on coming back, while a fresh one is made.
    val loaded by produceState(model.lastReading?.takeIf { it.day == today }, goals) {
        val day = today.toEpochDay()
        val fresh = ReadingTop(
            day = today,
            period = model.period(earliest.toEpochDay(), day + 1) ?: return@produceState,
            ready = readyReviews(model, today),
            lastMonth = model.period(day - 29, day + 1),
            monthBefore = model.period(day - 59, day - 29),
        )
        model.lastReading = fresh
        value = fresh
    }
    Column(Modifier.fillMaxSize().background(palette.paper).padding(top = insets.calculateTopPadding())) {
        PageTop("Reading") { TextButton("Goals") { settingGoals = true } }
        AnimatedVisibility(loaded != null, enter = fadeIn(switchSpec())) {
            val top = loaded ?: model.lastReading ?: return@AnimatedVisibility
            val period = top.period
            LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = 24.dp, end = 24.dp, bottom = insets.calculateBottomPadding() + DOCK_ROOM)) {
                item("today") { Today(period, goals, today) { settingGoals = true } }
                item("ready") { ReadyReviews(top.ready) { reviewing = it } }
                item("week") { Week(period, today.toEpochDay()) }
                item("goals") { Goals(goals, period, today, weekStart) { settingGoals = true } }
                item("pace") { Pace(top.lastMonth, top.monthBefore) }
                item("books") { BooksThisYear(model, period, goals, today) { settingGoals = true } }
                item("month") { MonthInReading(model, today, waiting(today)) { reviewing = it } }
                item("year") { YearInReading(model, today, waiting(today)) { reviewing = it } }
            }
        }
    }
    LaunchedEffect(reviewing != null) { model.isReviewing = reviewing != null }
    DisposableEffect(Unit) { onDispose { model.isReviewing = false } }
    if (settingGoals) GoalsSheet(goals, model.settings::chooseGoals) { settingGoals = false }
    AnimatedVisibility(reviewing != null, enter = fadeIn(tween(220)), exit = fadeOut(tween(180))) {
        // Kept while fading out.
        val shown = remember { mutableStateOf(reviewing) }
        reviewing?.let { shown.value = it }
        shown.value?.let { ReviewScreen(it, model) { reviewing = null } }
    }
}

/** What the top of the page shows, loaded together. */
class ReadingTop(val day: LocalDate, val period: Period, val ready: List<Review>, val lastMonth: Period?, val monthBefore: Period?)

/** The look backs waiting at the top of the page, if any have something to show. */
private suspend fun readyReviews(model: AppModel, today: LocalDate): List<Review> {
    val found = mutableListOf<Review>()
    val waiting = waiting(today)
    waiting.year?.let { year ->
        val first = LocalDate.of(year, 1, 1)
        model.period(first.toEpochDay(), first.plusYears(1).toEpochDay())?.let { found += yearReview(it, year) }
    }
    waiting.month?.let { month ->
        model.period(month.atDay(1).toEpochDay(), month.plusMonths(1).atDay(1).toEpochDay())?.let { found += monthReview(it, month) }
    }
    return found.filter { !it.isEmpty }
}

/**
 * Right after a month ends, and from December on for the year, a card at the
 * top offers the look back. Nothing is sent: it waits here to be opened.
 */
@Composable
private fun ReadyReviews(ready: List<Review>, onOpen: (Review) -> Unit) {
    Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for (review in ready) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(palette.surface)
                    .clickable(role = Role.Button) { onOpen(review) }
                    .padding(horizontal = 18.dp, vertical = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Words("Your ${review.name} in reading", Type.title)
                    Words("A look back, to keep or to share", Type.small, Modifier.padding(top = 2.dp), palette.muted)
                }
                val accent = palette.accent
                Canvas(Modifier.size(14.dp).clearAndSetSemantics {}) { LaterIcon(accent) }
            }
        }
    }
}

/** The year and the month whose look backs wait at the top of the page, if any. */
private class Waiting(val year: Int?, val month: YearMonth?)

private fun waiting(today: LocalDate) = Waiting(
    year = when {
        today.monthValue == 12 -> today.year
        today.monthValue == 1 && today.dayOfMonth <= REVIEW_DAYS -> today.year - 1
        else -> null
    },
    month = if (today.dayOfMonth <= REVIEW_DAYS) YearMonth.from(today).minusMonths(1) else null,
)

/** Days after a month or a year ends that its look back waits at the top. */
private const val REVIEW_DAYS = 7

/** Opens the look back, if there is enough to look back on. */
@Composable
private fun LookBack(period: Period?, review: (Period) -> Review, onOpen: (Review) -> Unit) {
    val found = period?.let(review)?.takeIf { !it.isEmpty } ?: return
    TextButton("Look back at ${found.name}", Modifier.offset(x = (-24).dp)) { onOpen(found) }
}

/**
 * The top of the page: today against the day's goal in a large ring, the days
 * read in a row with a flame, and the last seven days against the week before.
 */
@Composable
private fun Today(period: Period, goals: Goals, today: LocalDate, onSetGoals: () -> Unit) {
    val colors = palette
    val day = today.toEpochDay()
    val times = period.days.associate { it.day to it.seconds }
    fun on(d: Long) = times[d] ?: 0L
    val todaySeconds = on(day)
    val read = times.filterValues { it >= 60 }.keys
    val hasReadToday = day in read
    // A run still counts until today is over.
    var streak = 0
    var back = if (hasReadToday) day else day - 1
    while (back in read) {
        streak++
        back--
    }
    val longest = longestRun(read.filter { LocalDate.ofEpochDay(it).year == today.year }).first
    val week = (0..6).sumOf { on(day - it) }
    val before = (7..13).sumOf { on(day - it) }
    val goal = goals.dayMinutes.toLong() * 60

    Row(
        Modifier
            .fillMaxWidth()
            .padding(top = 8.dp)
            .clip(RoundedCornerShape(24.dp))
            .background(Brush.linearGradient(listOf(colors.accent.copy(alpha = 0.16f), colors.surface)))
            .padding(20.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // Today, against the goal if there is one.
        val minutes = todaySeconds / 60
        val said = if (goal > 0) "Today: ${shortMinutes(todaySeconds / 60)} of ${shortMinutes(goal / 60)}" else "Today: ${shortMinutes(todaySeconds / 60)}"
        Box(
            Modifier.size(124.dp).clip(RoundedCornerShape(62.dp)).clickable(onClickLabel = "Change goals", onClick = onSetGoals)
                .semantics(mergeDescendants = true) { contentDescription = said },
            Alignment.Center,
        ) {
            Canvas(Modifier.fillMaxSize()) {
                val width = 10.dp.toPx()
                val inset = width / 2
                val arc = Size(size.width - width, size.height - width)
                drawArc(colors.line, 0f, 360f, false, Offset(inset, inset), arc, style = Stroke(width))
                val share = if (goal > 0) (todaySeconds.toFloat() / goal).coerceIn(0f, 1f) else 0f
                if (share > 0f) drawArc(colors.accent, -90f, 360f * share, false, Offset(inset, inset), arc, style = Stroke(width, cap = StrokeCap.Round))
            }
            Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.clearAndSetSemantics {}) {
                Words(shortMinutes(minutes), Type.display.copy(fontSize = 28.sp, lineHeight = 32.sp))
                Words(if (goal > 0) "of ${shortMinutes(goal / 60)} today" else "today", Type.small, color = colors.muted)
            }
        }
        Column(Modifier.weight(1f).padding(start = 20.dp).semantics(mergeDescendants = true) {}) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                val lit = streak > 0
                Canvas(Modifier.size(width = 22.dp, height = 28.dp)) { Flame(if (lit) colors.accent else colors.line, if (lit && hasReadToday) colors.accent.copy(alpha = 0.45f) else colors.paper) }
                Words(
                    if (streak == 0) "No run yet" else "$streak",
                    if (streak == 0) Type.title else Type.display,
                    Modifier.padding(start = 8.dp),
                )
            }
            Words(
                when {
                    streak == 0 -> "Read today to start one"
                    !hasReadToday -> if (streak == 1) "day in a row. Read today to keep it" else "days in a row. Read today to keep it"
                    streak >= longest && streak > 1 -> "days in a row, your longest this year"
                    streak == 1 -> "day in a row"
                    else -> "days in a row. Longest this year: $longest"
                },
                Type.small, Modifier.padding(top = 2.dp), colors.muted,
            )
            Box(Modifier.padding(vertical = 12.dp).fillMaxWidth().height(1.dp).background(colors.line))
            Words(if (week < 60) "Nothing this week" else duration(week), Type.title)
            val difference = week - before
            val compared = when {
                week < 60 && before < 60 -> "Open a book, and your reading shows here"
                before < 60 -> "in seven days"
                kotlin.math.abs(difference) < 5 * 60 -> "in seven days, about as before"
                difference > 0 -> "in seven days, ${duration(difference)} more"
                else -> "in seven days, ${duration(-difference)} less"
            }
            Words(compared, Type.small, color = if (difference > 5 * 60 && before >= 60) colors.accent else colors.muted)
        }
    }
}

/** A flame, the inside lit in [core] once today is read. */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.Flame(color: Color, core: Color) {
    val w = size.width
    val h = size.height
    val outer = Path().apply {
        moveTo(w * 0.5f, 0f)
        cubicTo(w * 0.62f, h * 0.22f, w, h * 0.38f, w, h * 0.66f)
        cubicTo(w, h * 0.88f, w * 0.78f, h, w * 0.5f, h)
        cubicTo(w * 0.22f, h, 0f, h * 0.88f, 0f, h * 0.66f)
        cubicTo(0f, h * 0.48f, w * 0.18f, h * 0.36f, w * 0.26f, h * 0.24f)
        cubicTo(w * 0.3f, h * 0.38f, w * 0.38f, h * 0.44f, w * 0.42f, h * 0.44f)
        cubicTo(w * 0.36f, h * 0.26f, w * 0.42f, h * 0.1f, w * 0.5f, 0f)
        close()
    }
    drawPath(outer, color)
    val inner = Path().apply {
        moveTo(w * 0.5f, h * 0.5f)
        cubicTo(w * 0.62f, h * 0.62f, w * 0.72f, h * 0.7f, w * 0.72f, h * 0.8f)
        cubicTo(w * 0.72f, h * 0.92f, w * 0.62f, h * 0.97f, w * 0.5f, h * 0.97f)
        cubicTo(w * 0.38f, h * 0.97f, w * 0.28f, h * 0.92f, w * 0.28f, h * 0.8f)
        cubicTo(w * 0.28f, h * 0.68f, w * 0.42f, h * 0.6f, w * 0.5f, h * 0.5f)
        close()
    }
    drawPath(inner, core)
}


/** The last seven days: how long, against the week before, and a bar for each day. */
@Composable
private fun Week(period: Period, today: Long) {
    val colors = palette
    fun on(day: Long) = period.days.firstOrNull { it.day == day }?.seconds ?: 0L
    val week = List(7) { on(today - 6 + it) }
    val total = week.sum()
    Column(Modifier.padding(top = 28.dp).semantics(mergeDescendants = true) {}) {
        Words("The last seven days", Type.small, color = colors.muted)
        val most = week.max().coerceAtLeast(1)
        Canvas(Modifier.fillMaxWidth().height(112.dp).padding(top = 20.dp).clearAndSetSemantics {}) {
            val step = size.width / 7
            val bar = step * 0.46f
            val radius = CornerRadius(bar / 2)
            week.forEachIndexed { i, seconds ->
                val left = step * i + (step - bar) / 2
                // An empty day is a small dot, so the week keeps its shape.
                val height = if (seconds == 0L) bar else (bar + (size.height - bar) * seconds / most)
                val color = when {
                    seconds == 0L -> colors.line
                    i == 6 -> colors.accent
                    else -> colors.accent.copy(alpha = 0.55f)
                }
                drawRoundRect(color, Offset(left, size.height - height), Size(bar, height), radius)
            }
        }
        Row(Modifier.fillMaxWidth().padding(top = 6.dp).clearAndSetSemantics {}) {
            for (i in 0 until 7) {
                val day = LocalDate.ofEpochDay(today - 6 + i)
                Words(
                    day.dayOfWeek.getDisplayName(TextStyle.NARROW_STANDALONE, Locale.getDefault()), Type.small, Modifier.weight(1f),
                    if (i == 6) colors.ink else colors.muted, align = TextAlign.Center,
                )
            }
        }
    }
}

@Composable
private fun Goals(goals: Goals, period: Period, today: LocalDate, weekStart: LocalDate, onSet: () -> Unit) {
    if (goals.isEmpty) {
        Card(Modifier.padding(top = 24.dp)) {
            ActionRow("Set a reading goal", "Minutes a day or a week, or books a month or a year.", onClick = onSet)
        }
        return
    }
    if (goals.weekMinutes == 0 && goals.monthBooks == 0) return
    fun secondsSince(day: LocalDate) = period.days.filter { it.day >= day.toEpochDay() }.sumOf { it.seconds }
    fun finishedSince(day: LocalDate) = period.finished.count { finishedOn(it) >= day }
    Row(Modifier.fillMaxWidth().padding(top = 32.dp), Arrangement.SpaceEvenly) {
        if (goals.weekMinutes > 0) Ring("This week", secondsSince(weekStart) / 60, goals.weekMinutes.toLong(), true, onSet)
        if (goals.monthBooks > 0) Ring("This month", finishedSince(today.withDayOfMonth(1)).toLong(), goals.monthBooks.toLong(), false, onSet)
    }
}

/** A goal as a ring that fills, with how far it has come inside. */
@Composable
private fun Ring(label: String, done: Long, wanted: Long, isTime: Boolean, onClick: () -> Unit) {
    val colors = palette
    val share = (done.toFloat() / wanted).coerceIn(0f, 1f)
    val reached = done >= wanted
    val inside = if (isTime) shortMinutes(done) else "$done"
    val goal = if (isTime) shortMinutes(wanted) else books(wanted)
    val said = if (reached) "$label: goal reached, $inside" else "$label: $inside of $goal"
    Column(
        Modifier.width(80.dp).clip(RoundedCornerShape(12.dp)).clickable(onClickLabel = "Change goals", onClick = onClick)
            .semantics(mergeDescendants = true) { contentDescription = said },
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.size(72.dp), Alignment.Center) {
            Canvas(Modifier.fillMaxSize()) {
                val width = 7.dp.toPx()
                val inset = width / 2
                val arc = Size(size.width - width, size.height - width)
                drawArc(colors.line, 0f, 360f, false, Offset(inset, inset), arc, style = Stroke(width))
                val sweep = 360f * share
                if (sweep > 0f) drawArc(colors.accent, -90f, sweep, false, Offset(inset, inset), arc, style = Stroke(width, cap = StrokeCap.Round))
            }
            if (reached) {
                Canvas(Modifier.size(24.dp)) { CheckIcon(colors.accent) }
            } else {
                Words(inside, Type.label, Modifier.clearAndSetSemantics {})
            }
        }
        Words(label, Type.small, Modifier.padding(top = 8.dp), colors.ink, maxLines = 1)
        Words(if (reached) inside else "of $goal", Type.small, color = colors.muted, maxLines = 1)
    }
}

/** The reading speed of the last 30 days on a dial, against the 30 before, and what it means. */
@Composable
private fun Pace(recent: Period?, before: Period?) {
    val colors = palette
    val speed = recent?.let { speedOf(it.totals) }
    val earlier = before?.let { speedOf(it.totals) }?.takeIf { it.unit == speed?.unit }
    Row(
        Modifier.fillMaxWidth().padding(top = 28.dp).clip(RoundedCornerShape(20.dp)).background(colors.surface).padding(20.dp)
            .semantics(mergeDescendants = true) {},
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Words("Your pace", Type.small, color = colors.muted)
            if (speed == null) {
                Words("–", Type.display, Modifier.padding(top = 2.dp))
                Words("Shows after a few minutes of reading", Type.small, color = colors.muted)
                return@Column
            }
            Words("${speed.perMinute}", Type.display.copy(fontSize = 40.sp, lineHeight = 44.sp), Modifier.padding(top = 2.dp))
            Words(speed.unit, Type.small, color = colors.ink)
            val isWords = speed.fast < 600
            val novel = (if (isWords) 90_000L else 200_000L) * 60 / speed.perMinute.coerceAtLeast(1)
            Words("A novel takes you about ${duration(novel)}", Type.small, Modifier.padding(top = 10.dp), colors.muted)
            if (earlier != null) {
                val change = speed.perMinute - earlier.perMinute
                Words(
                    when {
                        kotlin.math.abs(change) < 10 -> "Steady since last month"
                        change > 0 -> "$change faster than last month"
                        else -> "${-change} slower than last month"
                    },
                    Type.small, color = if (change >= 10) colors.accent else colors.muted,
                )
            }
        }
        if (speed != null) {
            // Where the speed sits between slow and fast reading.
            Canvas(Modifier.width(118.dp).height(66.dp).clearAndSetSemantics {}) {
                val stroke = 9.dp.toPx()
                val radius = size.width / 2 - stroke / 2
                val center = Offset(size.width / 2, size.height - stroke / 2)
                val box = Size(radius * 2, radius * 2)
                val corner = center - Offset(radius, radius)
                val at = ((speed.perMinute - speed.slow).toFloat() / (speed.fast - speed.slow)).coerceIn(0.03f, 0.97f)
                drawArc(colors.line, 180f, 180f, false, corner, box, style = Stroke(stroke, cap = StrokeCap.Round))
                drawArc(colors.accent, 180f, 180f * at, false, corner, box, style = Stroke(stroke, cap = StrokeCap.Round))
                val angle = Math.PI * (1 - at)
                val needle = radius - stroke * 1.6f
                drawLine(colors.ink, center, center + Offset((kotlin.math.cos(angle) * needle).toFloat(), -(kotlin.math.sin(angle) * needle).toFloat()), 3.dp.toPx(), StrokeCap.Round)
                drawCircle(colors.ink, 5.dp.toPx(), center)
            }
        }
    }
}

/**
 * The books finished this year: how many, against the year's goal with a mark
 * where today's share of it lies, and a column for each month with the covers
 * finished in it stacked up.
 */
@Composable
private fun BooksThisYear(model: AppModel, period: Period, goals: Goals, today: LocalDate, onSetGoals: () -> Unit) {
    val colors = palette
    val finished = period.finished.filter { finishedOn(it).year == today.year }.sortedBy { it.finishedAt }
    val count = finished.size
    val goal = goals.yearBooks
    val byMonth = (1..12).map { m -> finished.filter { finishedOn(it).monthValue == m } }
    val expected = goal * today.dayOfYear / today.lengthOfYear().toFloat()
    val said = buildString {
        append(if (count == 1) "1 book finished in ${today.year}" else "$count books finished in ${today.year}")
        if (goal > 0) append(", goal $goal")
    }
    Column(
        Modifier.fillMaxWidth().padding(top = 12.dp).clip(RoundedCornerShape(20.dp)).background(colors.surface)
            .clickable(onClickLabel = "Change goals", onClick = onSetGoals).padding(20.dp)
            .semantics(mergeDescendants = true) { contentDescription = said },
    ) {
        Words("Books in ${today.year}", Type.small, color = colors.muted)
        Row(Modifier.padding(top = 2.dp).clearAndSetSemantics {}, verticalAlignment = Alignment.Bottom) {
            Words("$count", Type.display.copy(fontSize = 40.sp, lineHeight = 44.sp))
            Words(
                if (goal > 0) "of $goal" else if (count == 1) "book finished" else "books finished",
                Type.body, Modifier.padding(start = 8.dp, bottom = 6.dp).weight(1f), colors.ink,
            )
            if (goal > 0) {
                val ahead = count - expected
                Words(
                    when {
                        count >= goal -> "Goal reached"
                        ahead >= 0.5f -> "Ahead of pace"
                        ahead > -0.5f -> "On pace"
                        else -> "${kotlin.math.ceil(-ahead).toInt()} behind pace"
                    },
                    Type.small, Modifier.padding(bottom = 8.dp), if (ahead > -0.5f) colors.accent else colors.muted,
                )
            }
        }
        if (goal > 0) {
            // The goal, and a mark where it should be by today.
            Canvas(Modifier.fillMaxWidth().padding(top = 10.dp).height(14.dp).clearAndSetSemantics {}) {
                val y = size.height / 2
                val track = 6.dp.toPx()
                drawLine(colors.line, Offset(track / 2, y), Offset(size.width - track / 2, y), track, StrokeCap.Round)
                val done = (count.toFloat() / goal).coerceIn(0f, 1f)
                if (done > 0f) drawLine(colors.accent, Offset(track / 2, y), Offset(track / 2 + (size.width - track) * done, y), track, StrokeCap.Round)
                val mark = track / 2 + (size.width - track) * (expected / goal).coerceIn(0f, 1f)
                drawLine(colors.ink, Offset(mark, 0f), Offset(mark, size.height), 2.dp.toPx(), StrokeCap.Round)
            }
        }
        // A column for each month, the covers finished in it stacked from the bottom like a bar.
        val tallest = byMonth.maxOf { it.size }.coerceIn(1, STACK)
        val cover = 22.dp
        val step = cover / 0.68f + 3.dp
        Row(
            Modifier.fillMaxWidth().padding(top = 18.dp).height(step * tallest + 14.dp).clearAndSetSemantics {},
            verticalAlignment = Alignment.Bottom,
        ) {
            byMonth.forEachIndexed { m, books ->
                Box(Modifier.weight(1f).fillMaxHeight(), Alignment.BottomCenter) {
                    val isFuture = m + 1 > today.monthValue
                    if (books.isEmpty()) {
                        Box(
                            Modifier.width(cover).height(4.dp).clip(RoundedCornerShape(2.dp))
                                .background(if (isFuture) colors.line.copy(alpha = 0.4f) else colors.line),
                        )
                    }
                    if (books.size > STACK) {
                        Words("+${books.size - STACK}", Type.small.copy(fontSize = 10.sp, lineHeight = 12.sp), Modifier.offset(y = -step * STACK), colors.muted)
                    }
                    books.take(STACK).forEachIndexed { i, book ->
                        Box(Modifier.offset(y = -step * i)) {
                            CoverOf(book.id, book.title, model, cover, Modifier.width(cover), shape = RoundedCornerShape(3.dp))
                        }
                    }
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(top = 6.dp).clearAndSetSemantics {}) {
            for (m in 1..12) {
                val name = java.time.Month.of(m).getDisplayName(TextStyle.NARROW_STANDALONE, Locale.getDefault())
                Words(
                    name, Type.small, Modifier.weight(1f),
                    if (m == today.monthValue) colors.ink else colors.muted, align = TextAlign.Center,
                )
            }
        }
        if (goal == 0 || count < goal) {
            val daysLeft = today.lengthOfYear() - today.dayOfYear + 1
            val line = when {
                goal == 0 && count == 0 -> "Finish a book and it shows here. Touch to set a goal for the year."
                goal == 0 -> "Touch to set a goal for the year."
                else -> {
                    val toGo = goal - count
                    val every = daysLeft / toGo
                    when {
                        toGo == 1 -> "One more in the $daysLeft days left."
                        every >= 2 -> "$toGo to go in $daysLeft days, about one every $every days."
                        else -> "$toGo to go in $daysLeft days."
                    }
                }
            }
            Words(line, Type.small, Modifier.padding(top = 14.dp), colors.muted)
        }
    }
}

/** Covers stacked in one month before the rest are left out. */
private const val STACK = 4

@Composable
private fun Card(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Column(modifier.clip(RoundedCornerShape(16.dp)).background(palette.surface).padding(horizontal = 16.dp, vertical = 4.dp)) { content() }
}

@Composable
private fun MonthInReading(model: AppModel, today: LocalDate, waiting: Waiting, onReview: (Review) -> Unit) {
    var back by rememberSaveable { mutableIntStateOf(0) }
    Column(Modifier.padding(top = 40.dp)) {
        val shown = YearMonth.from(today).minusMonths(back.toLong())
        val name = shown.month.getDisplayName(TextStyle.FULL_STANDALONE, Locale.getDefault()) + " " + shown.year
        Turner(name, (back < MONTHS_BACK), (back > 0), { back++ }, { back-- })
        Turning(back) { b ->
            val month = YearMonth.from(today).minusMonths(b.toLong())
            val first = month.atDay(1)
            val period by produceState<Period?>(null, month) {
                value = model.period(first.toEpochDay(), month.plusMonths(1).atDay(1).toEpochDay())
            }
            Column {
                Summary(period, month.lengthOfMonth())
                Calendar(month, period, today, model)
                // Books finished this month are on the calendar already.
                period?.let { MostRead(it, model) }
                if (month != waiting.month) LookBack(period, { monthReview(it, month) }, onReview)
            }
        }
    }
}

/** The month as a calendar: each day shaded by how long was read, and a cover on the day a book was finished. */
@Composable
private fun Calendar(month: YearMonth, period: Period?, today: LocalDate, model: AppModel) {
    val colors = palette
    val first = month.atDay(1)
    val seconds = period?.days.orEmpty().associate { it.day to it.seconds }
    val finished = period?.finished.orEmpty().associateBy { finishedOn(it).toEpochDay() }
    val most = seconds.values.maxOrNull()?.coerceAtLeast(1) ?: 1
    val firstDay = WeekFields.of(Locale.getDefault()).firstDayOfWeek
    val offset = (first.dayOfWeek.value - firstDay.value + 7) % 7
    val rows = (offset + month.lengthOfMonth() + 6) / 7
    Column(Modifier.padding(top = 16.dp)) {
        Row(Modifier.fillMaxWidth().clearAndSetSemantics {}) {
            for (i in 0 until 7) {
                Words(firstDay.plus(i.toLong()).getDisplayName(TextStyle.NARROW_STANDALONE, Locale.getDefault()), Type.small, Modifier.weight(1f), colors.muted, align = TextAlign.Center)
            }
        }
        for (row in 0 until rows) {
            Row(Modifier.fillMaxWidth().padding(top = 4.dp)) {
                for (column in 0 until 7) {
                    val index = row * 7 + column - offset
                    Box(Modifier.weight(1f).aspectRatio(1f).padding(2.dp)) {
                        if (index in 0 until month.lengthOfMonth()) {
                            val day = first.plusDays(index.toLong())
                            Day(day, seconds[day.toEpochDay()] ?: 0L, most, finished[day.toEpochDay()], day == today, model)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Day(day: LocalDate, seconds: Long, most: Long, finished: BookTime?, isToday: Boolean, model: AppModel) {
    val colors = palette
    val shape = RoundedCornerShape(8.dp)
    val said = buildString {
        append(shortDate(day))
        if (seconds >= 60) append(", ${duration(seconds)}")
        if (finished != null) append(", finished ${shownTitle(finished.title)}")
    }
    Box(
        Modifier.fillMaxSize().semantics { contentDescription = said },
        Alignment.Center,
    ) {
        if (finished != null) {
            CoverOf(finished.id, finished.title, model, 44.dp, Modifier.fillMaxSize(), ratio = 1f, shape = shape)
        } else {
            val share = if (seconds < 60) 0f else 0.3f + 0.7f * seconds / most
            Box(
                Modifier.fillMaxSize().clip(shape)
                    .background(if (share == 0f) colors.surface else colors.accent.copy(alpha = share))
                    .then(if (isToday) Modifier.border(1.5.dp, colors.accent, shape) else Modifier),
                Alignment.Center,
            ) {
                Words("${day.dayOfMonth}", Type.small, Modifier.clearAndSetSemantics {}, if (share > 0.6f) colors.onAccent else colors.muted)
            }
        }
    }
}

@Composable
private fun YearInReading(model: AppModel, today: LocalDate, waiting: Waiting, onReview: (Review) -> Unit) {
    var back by rememberSaveable { mutableIntStateOf(0) }
    Column(Modifier.padding(top = 44.dp)) {
        Turner("${today.year - back}", (back < YEARS_BACK), (back > 0), { back++ }, { back-- })
        Turning(back) { b ->
            val year = today.year - b
            val first = LocalDate.of(year, 1, 1)
            val period by produceState<Period?>(null, year) { value = model.period(first.toEpochDay(), first.plusYears(1).toEpochDay()) }
            Column {
                Summary(period, first.lengthOfYear())
                YearSquares(year, period, today)
                period?.let { p ->
                    if (p.totals.seconds > 0) {
                        val months = List(12) { m ->
                            val from = first.plusMonths(m.toLong()).toEpochDay()
                            val to = first.plusMonths(m + 1L).toEpochDay()
                            p.days.filter { d -> d.day in from until to }.sumOf { d -> d.seconds }
                        }
                        val busiest = months.indexOf(months.max())
                        val name = first.plusMonths(busiest.toLong()).month.getDisplayName(TextStyle.FULL_STANDALONE, Locale.getDefault())
                        Words("Most reading in $name: ${duration(months[busiest])}", Type.small, Modifier.padding(top = 10.dp), palette.muted)
                    }
                    if (year != today.year) Finished(p, year, model)
                }
                if (year != waiting.year) LookBack(period, { yearReview(it, year) }, onReview)
            }
        }
    }
}

/** The year as a row of small squares for each month, one for each day, darker the more was read. */
@Composable
private fun YearSquares(year: Int, period: Period?, today: LocalDate) {
    val colors = palette
    val seconds = period?.days.orEmpty().associate { it.day to it.seconds }
    val most = seconds.values.maxOrNull()?.coerceAtLeast(1) ?: 1
    val first = LocalDate.of(year, 1, 1)
    val letters = (1..12).map { java.time.Month.of(it).getDisplayName(TextStyle.NARROW_STANDALONE, Locale.getDefault()) }
    Row(Modifier.fillMaxWidth().padding(top = 16.dp).semantics { contentDescription = "Reading on each day of $year" }) {
        Column(Modifier.padding(end = 8.dp).clearAndSetSemantics {}) {
            for (letter in letters) {
                Box(Modifier.height(14.dp), Alignment.CenterStart) { Words(letter, Type.small.copy(fontSize = 10.sp, lineHeight = 12.sp), color = colors.muted) }
            }
        }
        Canvas(Modifier.weight(1f).height(14.dp * 12)) {
            val cell = size.width / 31
            val gap = cell * 0.18f
            val row = size.height / 12
            val square = minOf(cell, row) - gap
            val radius = CornerRadius(square * 0.28f)
            for (m in 0 until 12) {
                val month = first.plusMonths(m.toLong())
                for (d in 0 until month.lengthOfMonth()) {
                    val day = month.plusDays(d.toLong())
                    val read = seconds[day.toEpochDay()] ?: 0L
                    val color = when {
                        read >= 60 -> colors.accent.copy(alpha = 0.3f + 0.7f * read / most)
                        day.isAfter(today) -> colors.line.copy(alpha = 0.35f)
                        else -> colors.line
                    }
                    drawRoundRect(color, Offset(cell * d + gap / 2, row * m + (row - square) / 2), Size(square, square), radius)
                }
            }
        }
    }
}

/** Moves between periods with the one crossfade. */
@Composable
private fun Turning(back: Int, content: @Composable (Int) -> Unit) {
    AnimatedContent(back, transitionSpec = { across() }, label = "period") { content(it) }
}

/** A title with arrows to the period before and after. */
@Composable
private fun Turner(title: String, canGoBack: Boolean, canGoOn: Boolean, onBack: () -> Unit, onOn: () -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Words(title, Type.title.copy(fontSize = 24.sp, lineHeight = 30.sp), Modifier.weight(1f).semantics { heading() })
        IconButton("Earlier", color = if (canGoBack) palette.ink else palette.line, onClick = { if (canGoBack) onBack() }, draw = EarlierIcon)
        IconButton("Later", color = if (canGoOn) palette.ink else palette.line, onClick = { if (canGoOn) onOn() }, draw = LaterIcon)
    }
}

@Composable
private fun Summary(period: Period?, of: Int) {
    val totals = period?.totals
    if (totals == null || (totals.seconds < 60 && period.finished.isEmpty())) {
        Words(if (period == null) " " else "No reading yet.", Type.body, Modifier.padding(top = 2.dp), palette.muted)
        return
    }
    Words("${duration(totals.seconds)}  ·  read on ${totals.days} of $of days", Type.body, Modifier.padding(top = 2.dp), palette.muted)
}

/** The year's finished books, as a shelf of covers with the day each was finished. */
@Composable
private fun Finished(period: Period, year: Int, model: AppModel) {
    if (period.finished.isEmpty()) return
    val count = period.finished.size
    SectionTitle("$year  ·  ${if (count == 1) "1 book finished" else "$count books finished"}")
    val format = DateTimeFormatter.ofPattern("d MMM", Locale.getDefault())
    LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        items(period.finished, key = { it.id }) { book ->
            Column(
                Modifier.width(64.dp).semantics(mergeDescendants = true) {
                    contentDescription = "${shownTitle(book.title)}, finished ${shortDate(finishedOn(book))}"
                },
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                CoverOf(book.id, book.title, model, 64.dp, Modifier.fillMaxWidth())
                Words(finishedOn(book).format(format), Type.small, Modifier.padding(top = 6.dp).clearAndSetSemantics {}, palette.muted)
            }
        }
    }
}

/** The books read the most, each with a bar for how long. */
@Composable
private fun MostRead(period: Period, model: AppModel) {
    val colors = palette
    val most = period.books.filter { it.seconds >= 60 }.take(3)
    if (most.isEmpty()) return
    SectionTitle("Read the most")
    val longest = most.first().seconds.coerceAtLeast(1)
    for (book in most) {
        Row(Modifier.fillMaxWidth().padding(vertical = 6.dp).semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically) {
            CoverOf(book.id, book.title, model, 36.dp, Modifier.width(36.dp), shape = RoundedCornerShape(4.dp))
            Column(Modifier.weight(1f).padding(start = 14.dp)) {
                Row(verticalAlignment = Alignment.Bottom) {
                    Words(shownTitle(book.title), Type.body, Modifier.weight(1f), maxLines = 1)
                    Words(duration(book.seconds), Type.small, Modifier.padding(start = 12.dp), colors.muted)
                }
                Canvas(Modifier.padding(top = 6.dp).fillMaxWidth().height(6.dp).clearAndSetSemantics {}) {
                    val length = size.width * book.seconds / longest
                    drawRoundRect(colors.line, Offset.Zero, size, CornerRadius(size.height / 2))
                    drawRoundRect(colors.accent, Offset.Zero, Size(length.coerceAtLeast(size.height), size.height), CornerRadius(size.height / 2))
                }
            }
        }
    }
}

@Composable
private fun SectionTitle(text: String) =
    Words(text, Type.small, Modifier.padding(top = 22.dp, bottom = 10.dp).semantics { heading() }, palette.muted)

@Composable
private fun GoalsSheet(goals: Goals, onChange: (Goals) -> Unit, onClose: () -> Unit) {
    BottomSheet(onClose, spacing = Arrangement.spacedBy(8.dp)) {
        Words("Reading goals", Type.title, Modifier.semantics { heading() })
        Words("Choose the ones you want to see. The rest stay off.", Type.small, Modifier.padding(bottom = 8.dp), palette.muted)
        Choices("A day", DAY_MINUTES, goals.dayMinutes, ::minutesOrOff) { onChange(goals.copy(dayMinutes = it)) }
        Choices("A week", WEEK_MINUTES, goals.weekMinutes, ::minutesOrOff) { onChange(goals.copy(weekMinutes = it)) }
        Choices("A month", MONTH_BOOKS, goals.monthBooks, ::booksOrOff) { onChange(goals.copy(monthBooks = it)) }
        Choices("A year", YEAR_BOOKS, goals.yearBooks, ::booksOrOff) { onChange(goals.copy(yearBooks = it)) }
        Spacer(Modifier.height(8.dp))
    }
}

/** A stepper through a few sensible values. A value not among them goes to the nearest. */
@Composable
private fun Choices(label: String, values: List<Int>, current: Int, name: (Int) -> String, onChange: (Int) -> Unit) {
    val index = values.indices.minBy { kotlin.math.abs(values[it] - current) }
    Stepper(label, name(values[index]), values.indices, index) { onChange(values[it]) }
}

private fun shortMinutes(value: Long) = if (value < 60) "${value}m" else if (value % 60 == 0L) "${value / 60}h" else "${value / 60}h ${value % 60}m"
private fun books(value: Long) = if (value == 1L) "1 book" else "$value books"
private fun minutesOrOff(value: Int) = if (value == 0) "Off" else duration(value * 60L).replace(" min", "m").replace(" h", "h")
private fun booksOrOff(value: Int) = if (value == 0) "Off" else value.toString()

fun finishedOn(book: BookTime): LocalDate =
    java.time.Instant.ofEpochMilli(book.finishedAt).atZone(java.time.ZoneId.systemDefault()).toLocalDate()

/** Words a minute, to the nearest ten, once there is enough reading to tell. */
fun speedOf(words: Long, seconds: Long, least: Long = MIN_SPEED_TIME): Long? =
    if (seconds < least || words <= 0) null else ((words * 60.0 / seconds) / 10).toLong() * 10

/** A speed, what it counts, and where slow and fast reading lie in it. */
class Speed(val perMinute: Long, val unit: String, val slow: Int, val fast: Int)

/**
 * The speed in words, or in Chinese and Japanese characters if more of the
 * reading was in those.
 */
fun speedOf(totals: Totals, least: Long = MIN_SPEED_TIME): Speed? {
    val words = speedOf(totals.words, totals.wordSeconds, least)
    val chars = speedOf(totals.chars, totals.charSeconds, least)
    return when {
        chars != null && (words == null || totals.charSeconds > totals.wordSeconds) ->
            Speed(chars, "characters a minute", SLOW_CHARS, FAST_CHARS)
        words != null -> Speed(words, "words a minute", SLOW, FAST)
        else -> null
    }
}

/** Dates in the reader's own way, such as "14 Dec 2026". */
fun shortDate(day: LocalDate): String = day.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM))

private const val MIN_SPEED_TIME = 5 * 60L

/** The ends of the speed line, in words a minute. */
private const val SLOW = 100
private const val FAST = 500
private const val SLOW_CHARS = 150
private const val FAST_CHARS = 800
private const val MONTHS_BACK = 120
/** How far back a run of days in a row is counted. */
private const val STREAK_DAYS = 400L
private const val YEARS_BACK = 30
private val DAY_MINUTES = listOf(0, 10, 15, 20, 30, 45, 60, 90, 120)
private val WEEK_MINUTES = listOf(0, 60, 90, 120, 180, 240, 300, 420, 600, 840)
private val MONTH_BOOKS = listOf(0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20)
private val YEAR_BOOKS = listOf(0, 5, 10, 12, 15, 20, 24, 30, 36, 40, 50, 52, 75, 100)
