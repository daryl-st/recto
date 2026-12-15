package com.ryuk.recto.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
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
import androidx.compose.foundation.layout.IntrinsicSize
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
import androidx.compose.runtime.State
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
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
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

/** Reading goals, speed, and each month and year in reading. */
@Composable
fun ReadingPage(model: AppModel, onClose: () -> Unit) {
    BackHandler(onBack = onClose)
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    val today = remember { LocalDate.now() }
    var settingGoals by rememberSaveable { mutableStateOf(false) }
    val goals = model.settings.goals
    val weekStart = today.with(WeekFields.of(Locale.getDefault()).dayOfWeek(), 1)
    // Everything the top of the page needs: two weeks to compare, and the goals back to the start of the year.
    val earliest = minOf(today.withDayOfYear(1), weekStart, today.minusDays(13))
    val recent by produceState<Period?>(null, goals) { value = model.period(earliest.toEpochDay(), today.toEpochDay() + 1) }
    Column(Modifier.fillMaxSize().background(palette.paper).padding(top = insets.calculateTopPadding())) {
        PageTop("Reading") { TextButton("Goals") { settingGoals = true } }
        val period = recent ?: return@Column
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = 24.dp, end = 24.dp, bottom = insets.calculateBottomPadding() + DOCK_ROOM)) {
            item("week") { Week(period, today.toEpochDay()) }
            item("goals") { Goals(goals, period, today, weekStart) { settingGoals = true } }
            item("tiles") { Tiles(model, period, today) }
            item("month") { MonthInReading(model, today) }
            item("year") { YearInReading(model, today) }
        }
    }
    if (settingGoals) GoalsSheet(goals, model.settings::chooseGoals) { settingGoals = false }
}

/** Goes from 0 to 1 once, shortly after [key] first shows or changes, for charts that grow in. */
@Composable
private fun growing(key: Any?): State<Float> {
    val value = remember(key) { Animatable(0f) }
    LaunchedEffect(key) { value.animateTo(1f, tween(560, easing = FastOutSlowInEasing)) }
    return value.asState()
}

/** The last seven days: how long, against the week before, and a bar for each day. */
@Composable
private fun Week(period: Period, today: Long) {
    val colors = palette
    fun on(day: Long) = period.days.firstOrNull { it.day == day }?.seconds ?: 0L
    val week = List(7) { on(today - 6 + it) }
    val total = week.sum()
    val before = (7..13).sumOf { on(today - it) }
    val grow = growing(total)
    Column(Modifier.padding(top = 12.dp).semantics(mergeDescendants = true) {}) {
        Words("The last seven days", Type.small, color = colors.muted)
        Words(if (total < 60) "No reading yet" else duration(total), Type.display, Modifier.padding(top = 4.dp))
        val difference = total - before
        val compared = when {
            total < 60 && before < 60 -> "Open a book, and the time you spend reading shows here."
            before < 60 -> "Nothing in the week before"
            kotlin.math.abs(difference) < 5 * 60 -> "About the same as the week before"
            difference > 0 -> "${duration(difference)} more than the week before"
            else -> "${duration(-difference)} less than the week before"
        }
        Words(compared, Type.body, Modifier.padding(top = 2.dp), if (difference > 5 * 60 && before >= 60) colors.accent else colors.muted)
        val most = week.max().coerceAtLeast(1)
        Canvas(Modifier.fillMaxWidth().height(112.dp).padding(top = 20.dp).clearAndSetSemantics {}) {
            val step = size.width / 7
            val bar = step * 0.46f
            val radius = CornerRadius(bar / 2)
            week.forEachIndexed { i, seconds ->
                val left = step * i + (step - bar) / 2
                // An empty day is a small dot, so the week keeps its shape.
                val height = if (seconds == 0L) bar else (bar + (size.height - bar) * seconds / most * grow.value)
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
        Card(Modifier.padding(top = 28.dp)) {
            ActionRow("Set a reading goal", "Minutes a day or a week, or books a month or a year.", onClick = onSet)
        }
        return
    }
    fun secondsSince(day: LocalDate) = period.days.filter { it.day >= day.toEpochDay() }.sumOf { it.seconds }
    fun finishedSince(day: LocalDate) = period.finished.count { finishedOn(it) >= day }
    Row(Modifier.fillMaxWidth().padding(top = 32.dp), Arrangement.SpaceEvenly) {
        if (goals.dayMinutes > 0) Ring("Today", secondsSince(today) / 60, goals.dayMinutes.toLong(), true, onSet)
        if (goals.weekMinutes > 0) Ring("This week", secondsSince(weekStart) / 60, goals.weekMinutes.toLong(), true, onSet)
        if (goals.monthBooks > 0) Ring("This month", finishedSince(today.withDayOfMonth(1)).toLong(), goals.monthBooks.toLong(), false, onSet)
        if (goals.yearBooks > 0) Ring("This year", finishedSince(today.withDayOfYear(1)).toLong(), goals.yearBooks.toLong(), false, onSet)
    }
}

/** A goal as a ring that fills, with how far it has come inside. */
@Composable
private fun Ring(label: String, done: Long, wanted: Long, isTime: Boolean, onClick: () -> Unit) {
    val colors = palette
    val share = (done.toFloat() / wanted).coerceIn(0f, 1f)
    val grow = growing(done)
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
                val sweep = 360f * share * grow.value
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

/** Two numbers worth a glance: speed, and books finished this year. */
@Composable
private fun Tiles(model: AppModel, period: Period, today: LocalDate) {
    val colors = palette
    val month by produceState<Period?>(null) { value = model.period(today.toEpochDay() - 29, today.toEpochDay() + 1) }
    val speed = month?.let { speedOf(it.totals.words, it.totals.wordSeconds) }
    val thisYear = period.finished.count { finishedOn(it).year == today.year }
    val grow = growing(speed to thisYear)
    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min).padding(top = 28.dp), Arrangement.spacedBy(12.dp)) {
        Tile("Speed", speed?.toString() ?: "–", if (speed == null) "Needs a few minutes of reading" else "words a minute", Modifier.weight(1f)) {
            // Where the speed sits between slow and fast reading.
            Canvas(Modifier.fillMaxWidth().height(10.dp)) {
                val y = size.height / 2
                val stroke = 3.dp.toPx()
                drawLine(colors.line, Offset(stroke, y), Offset(size.width - stroke, y), stroke, StrokeCap.Round)
                if (speed != null) {
                    val share = ((speed - SLOW) / (FAST - SLOW).toFloat()).coerceIn(0f, 1f) * grow.value
                    val x = stroke + (size.width - 2 * stroke) * share
                    drawLine(colors.accent, Offset(stroke, y), Offset(x, y), stroke, StrokeCap.Round)
                    drawCircle(colors.accent, 5.dp.toPx(), Offset(x, y))
                }
            }
        }
        Tile("${today.year}", "$thisYear", if (thisYear == 1) "book finished" else "books finished", Modifier.weight(1f)) {
            // A spine for each book, up to a shelf's worth.
            Canvas(Modifier.fillMaxWidth().height(24.dp)) {
                val spine = 6.dp.toPx()
                val gap = 3.dp.toPx()
                val fits = ((size.width + gap) / (spine + gap)).toInt()
                val shown = minOf(thisYear, fits)
                // The shelf they stand on.
                drawLine(colors.line, Offset(0f, size.height - 1.dp.toPx()), Offset(size.width, size.height - 1.dp.toPx()), 2.dp.toPx(), StrokeCap.Round)
                for (i in 0 until shown) {
                    val appear = ((grow.value * (shown + 2)) - i).coerceIn(0f, 1f)
                    val tall = size.height * (0.72f + 0.28f * ((i * 37) % 5) / 4f) * appear
                    drawRoundRect(
                        if (i % 3 == 1) colors.accent.copy(alpha = 0.6f) else colors.accent,
                        Offset(i * (spine + gap), size.height - 2.dp.toPx() - tall), Size(spine, tall), CornerRadius(1.5.dp.toPx()),
                    )
                }
            }
        }
    }
}

@Composable
private fun Tile(label: String, number: String, meaning: String, modifier: Modifier, picture: @Composable () -> Unit) {
    Column(
        modifier.fillMaxHeight().clip(RoundedCornerShape(16.dp)).background(palette.surface).padding(16.dp)
            .semantics(mergeDescendants = true) {},
    ) {
        Words(label, Type.small, color = palette.muted)
        Row(Modifier.padding(top = 4.dp), verticalAlignment = Alignment.Bottom) {
            Words(number, Type.display)
        }
        Words(meaning, Type.small, Modifier.padding(bottom = 14.dp), palette.ink, maxLines = 2)
        Spacer(Modifier.weight(1f))
        picture()
    }
}

@Composable
private fun Card(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Column(modifier.clip(RoundedCornerShape(16.dp)).background(palette.surface).padding(horizontal = 16.dp, vertical = 4.dp)) { content() }
}

@Composable
private fun MonthInReading(model: AppModel, today: LocalDate) {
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
    val grow = growing(month to (period != null))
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
                            Day(day, seconds[day.toEpochDay()] ?: 0L, most, finished[day.toEpochDay()], day == today, grow, model)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Day(day: LocalDate, seconds: Long, most: Long, finished: BookTime?, isToday: Boolean, grow: State<Float>, model: AppModel) {
    val colors = palette
    val shape = RoundedCornerShape(8.dp)
    val said = buildString {
        append(shortDate(day))
        if (seconds >= 60) append(", ${duration(seconds)}")
        if (finished != null) append(", finished ${shownTitle(finished.title)}")
    }
    Box(
        Modifier.fillMaxSize()
            .graphicsLayer {
                val g = grow.value
                alpha = g
                scaleX = 0.8f + 0.2f * g
                scaleY = 0.8f + 0.2f * g
            }
            .semantics { contentDescription = said },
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
private fun YearInReading(model: AppModel, today: LocalDate) {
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
                    Finished(p, year, model)
                }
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
    val grow = growing(year to (period != null))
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
                    // The squares come in from the left, month by month.
                    val shown = ((grow.value * 1.4f) - d / 31f).coerceIn(0f, 1f)
                    if (shown == 0f) continue
                    val day = month.plusDays(d.toLong())
                    val read = seconds[day.toEpochDay()] ?: 0L
                    val color = when {
                        read >= 60 -> colors.accent.copy(alpha = (0.3f + 0.7f * read / most) * shown)
                        day.isAfter(today) -> colors.line.copy(alpha = 0.35f * shown)
                        else -> colors.line.copy(alpha = shown)
                    }
                    drawRoundRect(color, Offset(cell * d + gap / 2, row * m + (row - square) / 2), Size(square, square), radius)
                }
            }
        }
    }
}

/** Moves between periods, sliding the way time went. */
@Composable
private fun Turning(back: Int, content: @Composable (Int) -> Unit) {
    AnimatedContent(
        back,
        transitionSpec = {
            val earlier = targetState > initialState
            (slideInHorizontally(tween(260)) { if (earlier) -it / 5 else it / 5 } + fadeIn(tween(200))) togetherWith
                (slideOutHorizontally(tween(220)) { if (earlier) it / 5 else -it / 5 } + fadeOut(tween(160))) using
                SizeTransform(clip = false)
        },
        label = "period",
    ) { content(it) }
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
    val parts = listOfNotNull(
        duration(totals.seconds),
        "read on ${totals.days} of $of days",
        books(period.finished.size.toLong()) + " finished",
        speedOf(totals.words, totals.wordSeconds, MIN_SPEED_TIME)?.let { "about $it words a minute" },
    )
    Words(parts.joinToString("  ·  "), Type.body, Modifier.padding(top = 2.dp), palette.muted)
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
    val grow = growing(most.map { it.id to it.seconds })
    for (book in most) {
        Row(Modifier.fillMaxWidth().padding(vertical = 6.dp).semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically) {
            CoverOf(book.id, book.title, model, 36.dp, Modifier.width(36.dp), shape = RoundedCornerShape(4.dp))
            Column(Modifier.weight(1f).padding(start = 14.dp)) {
                Row(verticalAlignment = Alignment.Bottom) {
                    Words(shownTitle(book.title), Type.body, Modifier.weight(1f), maxLines = 1)
                    Words(duration(book.seconds), Type.small, Modifier.padding(start = 12.dp), colors.muted)
                }
                Canvas(Modifier.padding(top = 6.dp).fillMaxWidth().height(6.dp).clearAndSetSemantics {}) {
                    val length = size.width * book.seconds / longest * grow.value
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

/** Dates in the reader's own way, such as "14 Dec 2026". */
fun shortDate(day: LocalDate): String = day.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM))

private const val MIN_SPEED_TIME = 5 * 60L

/** The ends of the speed line, in words a minute. */
private const val SLOW = 100
private const val FAST = 500
private const val MONTHS_BACK = 120
private const val YEARS_BACK = 30
private val DAY_MINUTES = listOf(0, 10, 15, 20, 30, 45, 60, 90, 120)
private val WEEK_MINUTES = listOf(0, 60, 90, 120, 180, 240, 300, 420, 600, 840)
private val MONTH_BOOKS = listOf(0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20)
private val YEAR_BOOKS = listOf(0, 5, 10, 12, 15, 20, 24, 30, 36, 40, 50, 52, 75, 100)
