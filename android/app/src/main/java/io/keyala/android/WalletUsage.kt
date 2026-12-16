package io.keyala.android

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.Color
import androidx.compose.material3.IconButton
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.serialization.json.*
import okhttp3.HttpUrl.Companion.toHttpUrl
import java.math.BigDecimal
import java.text.NumberFormat
import java.time.LocalDate
import java.time.ZoneOffset
import java.time.temporal.ChronoUnit
import java.util.Locale

internal fun walletPath(path: String, vararg params: Pair<String, String?>): String {
    val url = ("https://invalid.example" + path).toHttpUrl().newBuilder().apply {
        params.forEach { (key, value) -> if (value != null) addQueryParameter(key, value) }
    }.build()
    return url.encodedPath + (url.encodedQuery?.let { "?$it" } ?: "")
}

internal data class WalletPeriod(val from: LocalDate, val to: LocalDate) {
    val days get() = ChronoUnit.DAYS.between(from, to).toInt()
}
internal fun walletPeriod(range: Int, today: LocalDate = LocalDate.now(ZoneOffset.UTC)): WalletPeriod {
    val end = today.plusDays(1)
    return WalletPeriod(if (range == 0) end.minusDays(7) else if (range == 1) end.minusDays(30) else end.minusMonths(6), end)
}

internal fun parseStatementPeriod(from: String, through: String): WalletPeriod? = runCatching {
    val start = LocalDate.parse(from)
    val end = LocalDate.parse(through).plusDays(1)
    require(start < end && ChronoUnit.DAYS.between(start, end) <= 366)
    WalletPeriod(start, end)
}.getOrNull()

internal fun JsonObject.decimal(key: String): BigDecimal? = text(key).toBigDecimalOrNull()

internal fun JsonObject.tokens(field: String): BigDecimal? =
    text(field).toLongOrNull()?.takeIf { it >= 0L }?.toBigDecimal()

private val maxTokenTotal = Long.MAX_VALUE.toBigDecimal()

internal enum class WalletMetric {
    Money, Usage;

    fun amount(stats: JsonObject): BigDecimal? = when (this) {
        Money -> stats.cost()
        Usage -> {
            val input = stats.tokens("input_tokens")
            val output = stats.tokens("output_tokens")
            if (input != null && output != null) (input + output).takeIf { it <= maxTokenTotal } else null
        }
    }

    fun formatted(stats: JsonObject, locale: Locale): String? = amount(stats)?.let { amount ->
        when (this) {
            Money -> money(JsonPrimitive(amount))
            Usage -> NumberFormat.getIntegerInstance(locale).format(amount)
        }
    }
}

internal fun JsonObject.reportedUsageOnly(): Boolean =
    (text("unmetered").toLongOrNull() ?: 0L) > 0L ||
        (text("uncertain").toLongOrNull() ?: 0L) > 0L ||
        ((text("requests").toLongOrNull() ?: 0L) > 0L && WalletMetric.Usage.amount(this) == null)

internal data class DailySeries(val label: String, val points: Map<LocalDate, JsonObject>)
internal fun JsonObject.dailySeries(): List<DailySeries> {
    fun points(series: JsonElement?) = series?.objects().orEmpty().mapNotNull { point ->
        runCatching { LocalDate.parse(point.text("date")) to point }.getOrNull()
    }.filter { (_, point) -> (point.text("requests").toLongOrNull() ?: 0L) > 0L }.toMap()
    val totals = points(get("series"))
    val groups = get("groups")?.objects().orEmpty().map { group ->
        DailySeries(group.text("label").ifBlank { group.text("id") }, points(group["series"]))
    }
    if (text("group_by") != "key") return groups.ifEmpty { listOf(DailySeries("", totals)) }
    val counts = listOf("requests", "completed", "failed", "denied", "expired", "uncertain",
        "pending", "unmetered")
    val unattributed = totals.mapNotNull { (date, point) ->
        val attributed = groups.mapNotNull { it.points[date] }
        val remainder = counts.associateWith { field ->
            (point.text(field).toLongOrNull() ?: 0L) - attributed.sumOf { it.text(field).toLongOrNull() ?: 0L }
        }
        if (remainder.getValue("requests") <= 0) return@mapNotNull null
        date to buildJsonObject {
            remainder.forEach { (field, count) -> put(field, count) }
            for (field in listOf("input_tokens", "output_tokens")) {
                val known = attributed.mapNotNull { it.tokens(field) }
                val residual = point.tokens(field)?.minus(known.sumOf { it })
                // shortcut: a zero shared with attributed rows stays unknown until per-day unattributed token presence is available.
                put(field, residual?.takeIf { it.signum() > 0 || known.isEmpty() }?.let(::JsonPrimitive) ?: JsonNull)
            }
            if (remainder.getValue("completed") > remainder.getValue("unmetered")) {
                val total = point.text("cost_micro").toLongOrNull() ?: 0L
                put("cost_micro", total - attributed.sumOf { it.text("cost_micro").toLongOrNull() ?: 0L })
            }
        }
    }.toMap()
    return groups + listOfNotNull(unattributed.takeIf { it.isNotEmpty() }?.let { DailySeries("", it) })
}

internal fun JsonObject.cost(field: String = "cost_micro"): BigDecimal? = decimal(field)?.movePointLeft(6)

@Composable internal fun WalletMetricFields(metric: WalletMetric, stats: JsonObject, daily: Boolean = false) {
    val locale = LocalConfiguration.current.locales[0]
    if (metric == WalletMetric.Money) {
        Field(if (daily) Text.Actual else Text.KnownCost, metric.formatted(stats, locale) ?: "—")
    } else {
        val format = NumberFormat.getIntegerInstance(locale)
        Field(Text.TotalTokens, metric.formatted(stats, locale) ?: "—")
        Field(Text.InputTokens, stats.tokens("input_tokens")?.let(format::format) ?: "—")
        Field(Text.OutputTokens, stats.tokens("output_tokens")?.let(format::format) ?: "—")
        if (stats.reportedUsageOnly()) Hint(t(Text.ReportedUsageOnly))
    }
}

@Composable
internal fun usageData(vm: KeyalaViewModel, scope: WalletScope, period: WalletPeriod, reload: Int, refresh: Int): JsonObject? {
    var data by remember(period, scope) { mutableStateOf<JsonObject?>(null) }
    var failed by remember(period, scope) { mutableStateOf(false) }
    var retry by remember { mutableIntStateOf(0) }
    LaunchedEffect(vm, period, scope, reload, retry, refresh) {
        failed = false
        try {
            data = vm.walletGet(walletPath("/v1/me/usage",
                "from" to period.from.toString(), "to" to period.to.toString(), "bucket" to "day",
                "group_by" to when (scope.type) { "all" -> "vendor"; "vendor", "project" -> "key"; else -> "app" },
                "vendor" to scope.vendor, "key_id" to scope.id.takeIf { scope.type == "key" },
                "project" to scope.id.takeIf { scope.type == "project" },
            )).jsonObject
        } catch (e: CancellationException) { throw e } catch (_: Exception) { failed = true }
    }
    if (failed) TextButton(onClick = { retry++ }) { Text(t(Text.Refresh)) }
    else if (data == null) androidx.compose.material3.LinearProgressIndicator(Modifier.fillMaxWidth())
    return data
}

@Composable
internal fun UsagePanel(vm: KeyalaViewModel, scope: WalletScope, metric: WalletMetric, reload: Int, refresh: Int) {
    var range by androidx.compose.runtime.saveable.rememberSaveable { mutableIntStateOf(1) }
    val period = remember(range, refresh) { walletPeriod(range) }
    var day by remember(period, scope) { mutableStateOf(period.to.minusDays(1)) }
    ShellSegments(listOf(t(Text.Last7), t(Text.Last30), t(Text.Last6Months)), range) { range = it }
    val data = usageData(vm, scope, period, reload, refresh) ?: return
    val groups = remember(data) { data.dailySeries() }
    val cursorColor = MaterialTheme.colorScheme.onSurface
    val groupColors = listOf(Color(0xFF52A57B), Color(0xFFDC8854), Color(0xFF8288D2), Color(0xFF429AC9), Color(0xFFC85F83), Color(0xFFB19A48))
    val locale = LocalConfiguration.current.locales[0]
    Text(metric.formatted(data.obj("totals"), locale) ?: "—", style = MaterialTheme.typography.headlineLarge)
    Text("${period.from} – ${period.to.minusDays(1)} UTC", style = MaterialTheme.typography.bodySmall)
    val chartLabel = t(if (metric == WalletMetric.Money) Text.CostChart else Text.TokenChart)
    val stacks = remember(groups, period, metric) { walletChart(groups, period, metric) }
    if (stacks.none { points -> points.any { it != null } }) {
        Hint(t(if (metric == WalletMetric.Money) Text.NoChartCost else Text.NoChartTokens))
    } else Canvas(Modifier.fillMaxWidth().height(130.dp).semantics { contentDescription = chartLabel }
        .pointerInput(period) { detectTapGestures { tap -> day = period.from.plusDays((tap.x / size.width * period.days).toInt().coerceIn(0, period.days - 1).toLong()) } }) {
        val max = stacks.flatten().maxOfOrNull { it?.top ?: 0f }?.takeIf { it > 0 } ?: 1f
        val width = size.width / period.days
        val height = size.height * 0.96f
        fun x(i: Int) = (i + 0.5f) * width
        fun y(amount: Float) = size.height - amount / max * height
        stacks.forEachIndexed { index, points ->
            val color = groupColors[index % groupColors.size].copy(alpha = 0.78f)
            points.forEachIndexed { i, point ->
                if (point != null) drawRect(color, Offset(i * width + width * .06f, y(point.top)),
                    Size(width * .88f, y(point.base) - y(point.top)))
            }
            if (metric == WalletMetric.Usage) points.forEachIndexed { i, point ->
                if (point != null && point.zero) {
                    val line = 1.dp.toPx()
                    val zeroY = y(point.base).coerceAtMost(size.height - line / 2)
                    drawLine(color, Offset(i * width, zeroY), Offset((i + 1) * width, zeroY), line)
                }
            }
        }
        val selectedX = x(ChronoUnit.DAYS.between(period.from, day).toInt())
        drawLine(cursorColor, Offset(selectedX, 0f), Offset(selectedX, size.height), 1.dp.toPx())
    }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
        IconButton(onClick = { day = day.minusDays(1) }, enabled = day > period.from) { HomeIcon(R.drawable.ic_back, t(Text.PreviousDay)) }
        Text(day.toString(), style = MaterialTheme.typography.titleMedium)
        IconButton(onClick = { day = day.plusDays(1) }, enabled = day < period.to.minusDays(1)) { HomeIcon(R.drawable.ic_next, t(Text.NextDay)) }
    }
    val total = data["series"]?.objects()?.find { it.text("date") == day.toString() }
    if (total != null) WalletMetricFields(metric, total, daily = true)
    if (groups.none { day in it.points }) Hint(t(Text.NoDailyUsage))
    Panel {
        groups.forEachIndexed { index, group ->
            val point = group.points[day]
            var expanded by remember(day, group.label) { mutableStateOf(false) }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("●", Modifier.padding(start = 12.dp), color = groupColors[index % groupColors.size])
                PanelRow(group.label.ifBlank { t(Text.Unattributed) }, point?.let { t(Text.Requests) + "  " + it.text("requests") }.orEmpty(),
                    point?.let { metric.formatted(it, locale) } ?: "—", click = if (point != null) ({ expanded = !expanded }) else null)
            }
            if (expanded && point != null) Column(Modifier.padding(16.dp)) {
                listOf("completed" to Text.Completed, "failed" to Text.Failed, "denied" to Text.Denied, "expired" to Text.Expired,
                    "uncertain" to Text.Uncertain, "unmetered" to Text.Unmetered, "pending" to Text.Pending,
                    "input_tokens" to Text.InputTokens, "output_tokens" to Text.OutputTokens).forEach { (field, label) ->
                    Field(label, point.text(field).ifBlank { "—" })
                }
            }
        }
    }
    Hint(t(Text.UsageSource))
}

internal data class ChartBand(val base: Float, val top: Float, val zero: Boolean = top == base)
internal fun walletChart(groups: List<DailySeries>, period: WalletPeriod, metric: WalletMetric): List<List<ChartBand?>> {
    val base = FloatArray(period.days)
    return groups.map { group ->
        List(period.days) { index ->
            group.points[period.from.plusDays(index.toLong())]?.let(metric::amount)?.let { amount ->
                val start = base[index]
                base[index] += amount.toFloat().coerceAtLeast(0f)
                ChartBand(start, base[index], amount.signum() == 0)
            }
        }
    }
}
