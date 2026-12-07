package io.keyala.android

import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Test
import java.time.Instant
import java.time.LocalDate

class WidgetSnapshotTest {
    private val now = Instant.parse("2026-12-06T23:59:59Z")
    private val today = LocalDate.parse("2026-12-06")

    private fun totals(cost: Long?) = buildJsonObject {
        put("cost_micro", cost?.let(::JsonPrimitive) ?: JsonNull)
        put("unmetered", 3)
        put("uncertain", 1)
    }

    private fun spending(cost: Long?, vararg groups: Pair<String, Long?>) = buildJsonObject {
        put("generated_at", now.toString())
        put("source", "keyala")
        put("totals", totals(cost))
        putJsonArray("groups") {
            groups.forEach { (id, amount) -> addJsonObject { put("id", id); put("totals", totals(amount)) } }
        }
    }

    private fun daily(generatedAt: Instant = now) = buildJsonObject {
        put("source", "keyala")
        put("generated_at", generatedAt.toString())
        putJsonArray("series") {
            repeat(14) { index ->
                addJsonObject {
                    put("date", today.minusDays((13 - index).toLong()).toString())
                    put("cost_micro", if (index == 9) JsonPrimitive(0) else JsonNull)
                }
            }
        }
    }
    private fun inbox() = buildJsonObject { put("as_of", now.toString()); put("pending_count", 212) }

    @Test fun storesExactTotalsAndInboxWithoutExtraServerFields() {
        val snapshot = buildWidgetSnapshot(
            spending(210, "openai" to 100, "anthropic" to 80, "openrouter" to 30, "missing" to null),
            daily(), inbox(), today, now,
        )
        assertEquals(210L, snapshot.totalMicro)
        assertEquals(WidgetProvider("openai", 100), snapshot.leading)
        assertEquals(3, snapshot.otherCount)
        assertEquals(110L, snapshot.otherMicro)
        assertEquals(212L, snapshot.pendingCount)
        assertEquals(0L, snapshot.trendMicro[9])
        assertNull(snapshot.trendMicro[8])
        assertEquals(snapshot, wireJson.decodeFromString<WidgetSnapshot>(wireJson.encodeToString(snapshot)))
        assertFalse(wireJson.encodeToString(snapshot).contains("missing"))
    }

    @Test fun unknownAndKnownZeroAreDifferentAndStaleAfterTwentyFourHours() {
        val unknown = buildWidgetSnapshot(spending(null, "openai" to null), daily(), inbox(), today, now)
        val known = buildWidgetSnapshot(spending(0, "openai" to 0), daily(), inbox(), today, now)
        assertNull(unknown.totalMicro)
        assertEquals(0L, known.totalMicro)
        assertEquals(3L, unknown.unmetered)
        assertEquals(1L, unknown.uncertain)
        assertFalse(widgetStale(known.spendingAsOf, now.plusSeconds(86_400)))
        assertTrue(widgetStale(known.spendingAsOf, now.plusSeconds(86_401)))
        assertEquals(today, widgetDate(now))
        val oldest = buildWidgetSnapshot(spending(null), daily(now.minusSeconds(1)), inbox(), today, now)
        assertEquals(now.minusSeconds(1).toString(), oldest.spendingAsOf)
    }

    @Test fun rejectsPartialOrInconsistentRefresh() {
        assertTrue(runCatching { buildWidgetSnapshot(spending(100, "openai" to 99), daily(), inbox(), today, now) }.isFailure)
        assertTrue(runCatching { buildWidgetSnapshot(spending(null), daily(), buildJsonObject {}, today, now) }.isFailure)
        assertTrue(runCatching { buildWidgetSnapshot(spending(null), daily(), inbox(), today.plusDays(1), now) }.isFailure)
        assertTrue(runCatching { buildWidgetSnapshot(spending(null), daily(now.plusSeconds(301)), inbox(), today, now) }.isFailure)
    }
}
