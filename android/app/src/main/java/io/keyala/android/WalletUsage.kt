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
import androidx.compose.ui.graphics.Path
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
        Field(if (daily) Text.Actual else Text.KnownCost, metric.formatted(stats, locale) ?: t(Text.UnknownCost))
    } else {
        val format = NumberFormat.getIntegerInstance(locale)
        Field(Text.TotalTokens, metric.formatted(stats, locale) ?: "—")
        Field(Text.InputTokens, stats.tokens("input_tokens")?.let(format::format) ?: "—")
        Field(Text.OutputTokens, stats.tokens("output_tokens")?.let(format::format) ?: "—")
        if (stats.reportedUsageOnly()) Hint(t(Text.ReportedUsageOnly))
    }
}

@Composable internal fun UsagePanel(
    vm: KeyalaViewModel,
    scope: WalletScope,
    metric: WalletMetric,
    reload: Int,
    refresh: Int,
    updateSummary: (JsonObject) -> Unit,
) {
    var range by remember { mutableIntStateOf(1) }
    val period = remember(range, refresh) { walletPeriod(range) }
    var day by remember(period, scope) { mutableStateOf(period.to.minusDays(1)) }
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
            )).jsonObject.also(updateSummary)
        } catch (e: CancellationException) { throw e } catch (_: Exception) { failed = true }
    }
    val groups = remember(data) { data?.dailySeries().orEmpty() }
    val cursorColor = MaterialTheme.colorScheme.onSurface
    val groupColors = listOf(MaterialTheme.colorScheme.primary, MaterialTheme.colorScheme.tertiary,
        MaterialTheme.colorScheme.secondary, MaterialTheme.colorScheme.error)
    Receipt {
        Headline(t(Text.Usage))
        Hint(t(Text.UsageSource))
        if (scope.type != "all" || data == null) WalletMetricFields(metric, data?.obj("totals") ?: buildJsonObject {})
        listOf(Text.Last7, Text.Last30, Text.Last6Months).forEachIndexed { i, text -> Choice(t(text), range == i) { range = i } }
        if (failed) {
            Hint(t(Text.Error))
            TextButton(onClick = { retry++ }) { Text(t(Text.Refresh)) }
        } else if (data == null) {
            Hint(t(Text.Loading))
        } else {
            val chartLabel = t(if (metric == WalletMetric.Money) Text.CostChart else Text.TokenChart)
            val stacks = remember(groups, period, metric) { walletChart(groups, period, metric) }
            Text(chartLabel, style = MaterialTheme.typography.titleSmall)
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
                    var start = 0
                    while (start < points.size) {
                        if (points[start] == null) { start++; continue }
                        var end = start
                        while (end + 1 < points.size && points[end + 1] != null) end++
                        if (start == end) {
                            val point = points[start]!!
                            drawRect(color, Offset(start * width, y(point.top)), Size(width, y(point.base) - y(point.top)))
                        } else {
                            val path = Path().apply {
                                moveTo(x(start), y(points[start]!!.top))
                                for (i in start + 1..end) lineTo(x(i), y(points[i]!!.top))
                                for (i in end downTo start) lineTo(x(i), y(points[i]!!.base))
                                close()
                            }
                            drawPath(path, color)
                        }
                        start = end + 1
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
            Text(day.toString(), style = MaterialTheme.typography.titleMedium)
            TextButton(onClick = { day = day.minusDays(1) }, enabled = day > period.from) { Text(t(Text.PreviousDay)) }
            TextButton(onClick = { day = day.plusDays(1) }, enabled = day < period.to.minusDays(1)) { Text(t(Text.NextDay)) }
            val dayRows = groups.mapNotNull { series -> series.points[day]?.let { series.label to it } }
            if (dayRows.isEmpty()) Hint(t(Text.NoDailyUsage))
            dayRows.forEach { (name, point) ->
                Text(name.ifBlank { t(Text.Unattributed) }, style = MaterialTheme.typography.titleSmall)
                WalletMetricFields(metric, point, daily = true)
                listOf("requests" to Text.Requests, "completed" to Text.Completed, "failed" to Text.Failed,
                    "denied" to Text.Denied, "expired" to Text.Expired, "uncertain" to Text.Uncertain,
                    "unmetered" to Text.Unmetered, "pending" to Text.Pending).forEach { (field, label) ->
                    Field(label, point.text(field).ifBlank { "—" })
                }
                if (metric == WalletMetric.Money) {
                    Field(Text.InputTokens, point.text("input_tokens").ifBlank { "—" })
                    Field(Text.OutputTokens, point.text("output_tokens").ifBlank { "—" })
                }
            }
        }
    }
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
