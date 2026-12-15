package com.ryuk.recto.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.background
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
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
    // Everything the goals need, from the start of the year or the week, whichever is earlier.
    val weekStart = today.with(WeekFields.of(Locale.getDefault()).dayOfWeek(), 1)
    val earliest = minOf(today.withDayOfYear(1), weekStart)
    val recent by produceState<Period?>(null, goals) { value = model.period(earliest.toEpochDay(), today.toEpochDay() + 1) }
    Column(Modifier.fillMaxSize().background(palette.paper).padding(top = insets.calculateTopPadding())) {
        Row(Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton("Back to the shelf", onClick = onClose, draw = BackIcon)
            Words("Reading", Type.title, Modifier.weight(1f).padding(start = 12.dp).semantics { heading() })
            TextButton("Goals") { settingGoals = true }
        }
        val period = recent ?: return@Column
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = 28.dp, end = 28.dp, bottom = insets.calculateBottomPadding() + 32.dp)) {
            item("goals") { GoalList(goals, period, today, weekStart) { settingGoals = true } }
            item("week") {
                val days = period.days.filter { it.day > today.toEpochDay() - 7 }
                ReadingWeek(days, today.toEpochDay(), Modifier.padding(top = 24.dp))
            }
            item("speed") { Speed(model, today) }
            item("month") { MonthInReading(model, today) }
            item("year") { YearInReading(model, today) }
        }
    }
    if (settingGoals) GoalsSheet(goals, model.settings::chooseGoals) { settingGoals = false }
}

@Composable
private fun GoalList(goals: Goals, period: Period, today: LocalDate, weekStart: LocalDate, onSet: () -> Unit) {
    if (goals.isEmpty) {
        ActionRow("Set a reading goal", "Minutes a day or a week, or books a month or a year.", Modifier.padding(top = 8.dp), onSet)
        return
    }
    fun secondsSince(day: LocalDate) = period.days.filter { it.day >= day.toEpochDay() }.sumOf { it.seconds }
    fun finishedSince(day: LocalDate) = period.finished.count { finishedOn(it) >= day }
    Column(Modifier.padding(top = 8.dp), Arrangement.spacedBy(18.dp)) {
        if (goals.dayMinutes > 0) Goal("Today", secondsSince(today) / 60, goals.dayMinutes.toLong(), ::minutes)
        if (goals.weekMinutes > 0) Goal("This week", secondsSince(weekStart) / 60, goals.weekMinutes.toLong(), ::minutes)
        if (goals.monthBooks > 0) Goal("This month", finishedSince(today.withDayOfMonth(1)).toLong(), goals.monthBooks.toLong(), ::books)
        if (goals.yearBooks > 0) Goal("This year", finishedSince(today.withDayOfYear(1)).toLong(), goals.yearBooks.toLong(), ::books)
    }
}

/** How far a goal has come, as words and as a line that fills up. */
@Composable
private fun Goal(label: String, done: Long, wanted: Long, unit: (Long) -> String) {
    val colors = palette
    // "2 of 24 books", but "40 min of 1 h".
    val of = if (unit == ::books) "$done" else unit(done)
    val text = if (done >= wanted) "${unit(done)}, goal reached" else "$of of ${unit(wanted)}"
    Column(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom) {
            Words(label, Type.body, Modifier.weight(1f))
            Words(text, Type.label, color = if (done >= wanted) colors.accent else colors.ink)
        }
        Canvas(Modifier.fillMaxWidth().height(10.dp).padding(top = 6.dp).clearAndSetSemantics {}) {
            val stroke = size.height
            val y = size.height / 2
            drawLine(colors.line, Offset(stroke / 2, y), Offset(size.width - stroke / 2, y), stroke, StrokeCap.Round)
            val share = (done.toFloat() / wanted).coerceIn(0f, 1f)
            if (share > 0f) drawLine(colors.accent, Offset(stroke / 2, y), Offset(stroke / 2 + (size.width - stroke) * share, y), stroke, StrokeCap.Round)
        }
    }
}

@Composable
private fun Speed(model: AppModel, today: LocalDate) {
    val recent by produceState<Period?>(null) { value = model.period(today.toEpochDay() - 29, today.toEpochDay() + 1) }
    val period = recent ?: return
    Column(Modifier.padding(top = 28.dp).semantics(mergeDescendants = true) {}) {
        SectionTitle("Speed")
        val speed = speedOf(period.totals.words, period.totals.wordSeconds)
        if (speed == null) {
            Words("Recto learns how fast you read as you turn pages. It needs a few minutes of reading first.", Type.body, color = palette.muted)
        } else {
            Words("About $speed words a minute", Type.title)
            Words("while reading steadily, in the last 30 days", Type.small, Modifier.padding(top = 2.dp), palette.muted)
        }
    }
}

@Composable
private fun MonthInReading(model: AppModel, today: LocalDate) {
    var back by rememberSaveable { mutableIntStateOf(0) }
    val month = YearMonth.from(today).minusMonths(back.toLong())
    val first = month.atDay(1)
    val period by produceState<Period?>(null, month) {
        value = model.period(first.toEpochDay(), month.plusMonths(1).atDay(1).toEpochDay())
    }
    val name = month.month.getDisplayName(TextStyle.FULL_STANDALONE, Locale.getDefault()) + " " + month.year
    Column(Modifier.padding(top = 36.dp)) {
        Turner("$name in reading", (back < MONTHS_BACK), (back > 0), { back++ }, { back-- })
        val it = period ?: return@Column
        val days = List(month.lengthOfMonth()) { i -> it.days.firstOrNull { d -> d.day == first.toEpochDay() + i }?.seconds ?: 0L }
        Summary(it, month.lengthOfMonth())
        if (it.totals.seconds > 0) Bars(days, "Reading on each day of $name", Modifier.padding(top = 16.dp))
        Books(it)
    }
}

@Composable
private fun YearInReading(model: AppModel, today: LocalDate) {
    var back by rememberSaveable { mutableIntStateOf(0) }
    val year = today.year - back
    val first = LocalDate.of(year, 1, 1)
    val period by produceState<Period?>(null, year) { value = model.period(first.toEpochDay(), first.plusYears(1).toEpochDay()) }
    Column(Modifier.padding(top = 36.dp)) {
        Turner("$year in reading", (back < YEARS_BACK), (back > 0), { back++ }, { back-- })
        val it = period ?: return@Column
        val months = List(12) { m ->
            val from = first.plusMonths(m.toLong()).toEpochDay()
            val to = first.plusMonths(m + 1L).toEpochDay()
            it.days.filter { d -> d.day in from until to }.sumOf { d -> d.seconds }
        }
        Summary(it, first.lengthOfYear())
        if (it.totals.seconds > 0) {
            val busiest = months.indexOf(months.max())
            val name = first.plusMonths(busiest.toLong()).month.getDisplayName(TextStyle.FULL_STANDALONE, Locale.getDefault())
            Words("Most reading in $name: ${duration(months[busiest])}", Type.small, Modifier.padding(top = 6.dp), palette.muted)
            Bars(months, "Reading in each month of $year", Modifier.padding(top = 16.dp))
        }
        Books(it)
    }
}

/** A title with arrows to the period before and after. */
@Composable
private fun Turner(title: String, canGoBack: Boolean, canGoOn: Boolean, onBack: () -> Unit, onOn: () -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Words(title, Type.title, Modifier.weight(1f).semantics { heading() })
        IconButton("Earlier", color = if (canGoBack) palette.ink else palette.line, onClick = { if (canGoBack) onBack() }, draw = EarlierIcon)
        IconButton("Later", color = if (canGoOn) palette.ink else palette.line, onClick = { if (canGoOn) onOn() }, draw = LaterIcon)
    }
}

@Composable
private fun Summary(period: Period, of: Int) {
    val totals = period.totals
    if (totals.seconds < 60 && period.finished.isEmpty()) {
        Words("No reading yet.", Type.body, Modifier.padding(top = 4.dp), palette.muted)
        return
    }
    val parts = listOfNotNull(
        duration(totals.seconds),
        "read on ${totals.days} of $of days",
        books(period.finished.size.toLong()) + " finished",
        speedOf(totals.words, totals.wordSeconds, MIN_SPEED_TIME)?.let { "about $it words a minute" },
    )
    Words(parts.joinToString("  ·  "), Type.body, Modifier.padding(top = 4.dp))
}

@Composable
private fun Books(period: Period) {
    if (period.finished.isNotEmpty()) {
        SectionTitle("Finished")
        val format = DateTimeFormatter.ofPattern("d MMM", Locale.getDefault())
        for (book in period.finished) BookLine(book, finishedOn(book).format(format))
    }
    val most = period.books.filter { it.seconds >= 60 }.take(3)
    if (most.isNotEmpty()) {
        SectionTitle("Read the most")
        for (book in most) BookLine(book, duration(book.seconds))
    }
}

@Composable
private fun BookLine(book: BookTime, detail: String) {
    Row(Modifier.fillMaxWidth().padding(vertical = 6.dp).semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 16.dp)) {
            Words(book.title, Type.body, maxLines = 2)
            if (book.author.isNotEmpty()) Words(book.author, Type.small, color = palette.muted, maxLines = 1)
        }
        Words(detail, Type.small, color = palette.muted)
    }
}

/** Bars for time read, one for each day or month. */
@Composable
private fun Bars(values: List<Long>, description: String, modifier: Modifier = Modifier) {
    val colors = palette
    val most = values.max().coerceAtLeast(1)
    Canvas(modifier.fillMaxWidth().height(56.dp).semantics { contentDescription = description }) {
        val step = size.width / values.size
        val stroke = (step * 0.55f).coerceAtMost(10.dp.toPx())
        val bottom = size.height - stroke / 2
        val room = size.height - stroke
        values.forEachIndexed { i, seconds ->
            val x = step * (i + 0.5f)
            val top = bottom - room * seconds / most
            drawLine(if (seconds > 0) colors.accent else colors.line, Offset(x, bottom), Offset(x, top), stroke, StrokeCap.Round)
        }
    }
}

@Composable
private fun SectionTitle(text: String) =
    Words(text, Type.small, Modifier.padding(top = 20.dp, bottom = 4.dp).semantics { heading() }, palette.muted)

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

private fun minutes(value: Long) = duration(value * 60)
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
private const val MONTHS_BACK = 120
private const val YEARS_BACK = 30
private val DAY_MINUTES = listOf(0, 10, 15, 20, 30, 45, 60, 90, 120)
private val WEEK_MINUTES = listOf(0, 60, 90, 120, 180, 240, 300, 420, 600, 840)
private val MONTH_BOOKS = listOf(0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20)
private val YEAR_BOOKS = listOf(0, 5, 10, 12, 15, 20, 24, 30, 36, 40, 50, 52, 75, 100)
