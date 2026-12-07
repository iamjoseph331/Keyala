package io.keyala.android

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.*
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset

@Serializable internal data class WidgetProvider(val vendor: String, val costMicro: Long)

@Serializable internal data class WidgetSnapshot(
    val writtenAt: Long,
    val spendingAsOf: String,
    val totalMicro: Long?,
    val unmetered: Long,
    val uncertain: Long,
    val trendMicro: List<Long?>,
    val leading: WidgetProvider?,
    val otherCount: Int,
    val otherMicro: Long?,
    val inboxAsOf: String,
    val pendingCount: Long,
)

private fun JsonObject.count(field: String): Long =
    (get(field) as? JsonPrimitive)?.longOrNull?.also { require(it >= 0) } ?: error("Missing $field")

private fun JsonObject.micro(): Long? {
    if (get("cost_micro") is JsonNull) return null
    return count("cost_micro")
}

internal fun buildWidgetSnapshot(
    spending: JsonObject, daily: JsonObject, inbox: JsonObject, through: LocalDate, now: Instant,
): WidgetSnapshot {
    require(spending.text("source") == "keyala" && daily.text("source") == "keyala")
    val totals = spending.obj("totals")
    val total = totals.micro()
    val providers = requireNotNull(spending["groups"] as? JsonArray).map { it.jsonObject }
    val groups = providers.mapNotNull { group ->
            group.obj("totals").micro()?.let { WidgetProvider(group.text("id"), it) }
        }
        .sortedWith(compareByDescending<WidgetProvider> { it.costMicro }.thenBy { it.vendor })
    require((if (groups.isEmpty()) null else groups.fold(0L) { sum, item -> Math.addExact(sum, item.costMicro) }) == total)
    val leading = groups.firstOrNull()
    val otherCount = (providers.size - 1).coerceAtLeast(0)
    val rows = requireNotNull(daily["series"] as? JsonArray).map { it.jsonObject }
    require(rows.size == 14)
    val trend = rows.mapIndexed { index, point ->
        require(point.text("date") == through.minusDays((13 - index).toLong()).toString())
        point.micro()
    }
    val groupedTime = Instant.parse(spending.text("generated_at"))
    val dailyTime = Instant.parse(daily.text("generated_at"))
    val inboxTime = Instant.parse(inbox.text("as_of"))
    val latestAllowed = now.plusSeconds(300)
    require(groupedTime <= latestAllowed && dailyTime <= latestAllowed && inboxTime <= latestAllowed)
    val spendingAsOf = minOf(groupedTime, dailyTime).toString()
    val inboxAsOf = inboxTime.toString()
    val allowedVendor = setOf("openai", "anthropic", "openrouter")
    return WidgetSnapshot(
        now.toEpochMilli(), spendingAsOf, total, totals.count("unmetered"), totals.count("uncertain"),
        trend, leading?.let { it.copy(vendor = it.vendor.takeIf(allowedVendor::contains).orEmpty()) },
        otherCount, if (otherCount > 0 && total != null && leading != null) total - leading.costMicro else null,
        inboxAsOf, inbox.count("pending_count"),
    )
}

internal fun widgetStale(asOf: String, now: Instant = Instant.now()): Boolean =
    Duration.between(Instant.parse(asOf), now) > Duration.ofHours(24)

internal fun widgetDate(now: Instant = Instant.now()): LocalDate = now.atOffset(ZoneOffset.UTC).toLocalDate()
