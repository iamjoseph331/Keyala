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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.serialization.json.*
import okhttp3.HttpUrl.Companion.toHttpUrl
import java.math.BigDecimal
import java.time.LocalDate
import java.time.ZoneOffset
import java.time.temporal.ChronoUnit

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
                val total = point.text(field).toLongOrNull()
                val residual = total?.minus(attributed.sumOf { it.text(field).toLongOrNull() ?: 0L })
                // shortcut: a zero residual has unknown reporting coverage; expose it once the API supplies per-day unattributed token presence.
                put(field, residual?.takeIf { it > 0 || attributed.isEmpty() }?.let(::JsonPrimitive) ?: JsonNull)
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

@Composable internal fun UsagePanel(vm: KeyalaViewModel, scope: WalletScope, reload: Int, refresh: Int, updateSummary: (JsonObject) -> Unit) {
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
    val unknown = t(Text.UnknownCost)
    val groups = data?.dailySeries().orEmpty()
    val cursorColor = MaterialTheme.colorScheme.onSurface
    val groupColors = listOf(MaterialTheme.colorScheme.primary, MaterialTheme.colorScheme.tertiary,
        MaterialTheme.colorScheme.secondary, MaterialTheme.colorScheme.error)
    val known = data?.obj("totals")?.cost()
    Receipt {
        Headline(t(Text.Usage))
        Hint(t(Text.UsageSource))
        if (scope.type != "all" || data == null) Field(Text.KnownCost, known?.let { money(JsonPrimitive(it)) } ?: unknown)
        listOf(Text.Last7, Text.Last30, Text.Last6Months).forEachIndexed { i, text -> Choice(t(text), range == i) { range = i } }
        if (failed) {
            Hint(t(Text.Error))
            TextButton(onClick = { retry++ }) { Text(t(Text.Refresh)) }
        } else if (data == null) {
            Hint(t(Text.Loading))
        } else {
            val chartLabel = t(Text.UsageChart)
            val stacks = remember(groups, period) { walletChart(groups, period) }
            Canvas(Modifier.fillMaxWidth().height(130.dp).semantics { contentDescription = chartLabel }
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
                Field(Text.Actual, point.cost()?.let { money(JsonPrimitive(it)) } ?: unknown)
                listOf("requests" to Text.Requests, "completed" to Text.Completed, "failed" to Text.Failed,
                    "denied" to Text.Denied, "expired" to Text.Expired, "uncertain" to Text.Uncertain,
                    "unmetered" to Text.Unmetered, "pending" to Text.Pending, "input_tokens" to Text.InputTokens, "output_tokens" to Text.OutputTokens).forEach { (field, label) ->
                    Field(label, point.text(field).ifBlank { "—" })
                }
            }
        }
    }
}

internal data class ChartBand(val base: Float, val top: Float)
internal fun walletChart(groups: List<DailySeries>, period: WalletPeriod): List<List<ChartBand?>> {
    val base = FloatArray(period.days)
    return groups.map { group ->
        List(period.days) { index ->
            group.points[period.from.plusDays(index.toLong())]?.cost()?.let { amount ->
                val start = base[index]
                base[index] += amount.toFloat().coerceAtLeast(0f)
                ChartBand(start, base[index])
            }
        }
    }
}
