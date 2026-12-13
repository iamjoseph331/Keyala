package io.keyala.android

import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Test
import java.time.LocalDate
import java.util.Locale

class WalletTest {
    @Test fun keyChoicesFollowRegistryOrderAndRequireKeyCheck() {
        val registry = wireJson.parseToJsonElement("""
            [{"id":"elevenlabs","capabilities":["key_check"]},
             {"id":"gemini","capabilities":["proxy","key_check"],"key_pattern_hint":"Gemini API key"},
             {"id":"xai","capabilities":["proxy","key_check"]},
             {"id":"other","capabilities":["proxy"]}]
        """).objects()
        val choices = keyProviders(registry)
        assertEquals(listOf("elevenlabs", "gemini", "xai"), choices.map { it.text("id") })
        assertEquals("AQ.Ab… or AIza…", choices[1].keyHint())
        assertTrue(keyProviders(registry.takeLast(1)).isEmpty())
        assertEquals(listOf("openai", "anthropic", "openrouter"), keyProviders(emptyList()).map { it.text("id") })
    }

    @Test fun selectsOnlyActiveKeysForFrozenBillingVendor() {
        val direct = json("id" to "direct", "vendor" to "openai", "status" to "active")
        val routed = json("id" to "routed", "vendor" to "openrouter", "status" to "active")
        val removed = json("id" to "removed", "vendor" to "openrouter", "status" to "removed")
        val preview = json("vendor" to "openai", "billing_vendor" to "openrouter")
        assertEquals(listOf(routed), eligibleKeys(listOf(direct, routed, removed), preview.billingVendor()))
    }

    @Test fun usageChartUsesSelectedMetricAndPreservesMissingDatesAndKnownZero() {
        val data = wireJson.parseToJsonElement("""
            {"group_by":"vendor","groups":[
                {"id":"openai","series":[
                    {"date":"2026-12-01","requests":1,"cost_micro":3000000,"input_tokens":600,"output_tokens":400},
                    {"date":"2026-12-02","requests":1,"cost_micro":null,"input_tokens":10,"output_tokens":null},
                    {"date":"2026-12-03","requests":0,"cost_micro":null,"input_tokens":null,"output_tokens":null},
                    {"date":"2026-12-04","requests":1,"cost_micro":0,"input_tokens":0,"output_tokens":0}
                ]},
                {"id":"anthropic","series":[{"date":"2026-12-01","requests":1,"cost_micro":2000000,"input_tokens":400,"output_tokens":100}]}
            ]}
        """).jsonObject
        val window = parseStatementPeriod("2026-12-01", "2026-12-04")!!
        val series = data.dailySeries()
        val cost = walletChart(series, window, WalletMetric.Money)
        assertEquals(listOf(ChartBand(0f, 3f), null, null, ChartBand(0f, 0f)), cost[0])
        assertEquals(listOf(ChartBand(3f, 5f), null, null, null), cost[1])
        val usage = walletChart(series, window, WalletMetric.Usage)
        assertEquals(listOf(ChartBand(0f, 1000f), null, null, ChartBand(0f, 0f)), usage[0])
        assertEquals(listOf(ChartBand(1000f, 1500f), null, null, null), usage[1])
        val firstDay = series.first().points.getValue(window.from)
        assertEquals("\$3", WalletMetric.Money.formatted(firstDay, Locale.US))
        assertEquals("1,000", WalletMetric.Usage.formatted(firstDay, Locale.US))
        assertTrue(LocalDate.parse("2026-12-02") in series.first().points)
        assertFalse(LocalDate.parse("2026-12-03") in series.first().points)
    }

    @Test fun usageCountsOnlyReportedTokensAndPreservesLargeIntegers() {
        val stats = json("requests" to "1", "cost_micro" to "500", "input_tokens" to (Long.MAX_VALUE - 5).toString(),
            "output_tokens" to "5")
        assertEquals("\$0.0005", WalletMetric.Money.formatted(stats, Locale.US))
        assertEquals("9,223,372,036,854,775,807", WalletMetric.Usage.formatted(stats, Locale.US))
        val overflow = JsonObject(stats + ("output_tokens" to JsonPrimitive(6)))
        assertNull(WalletMetric.Usage.amount(overflow))
        assertTrue(overflow.reportedUsageOnly())
        assertFalse(stats.reportedUsageOnly())
        assertTrue(JsonObject(stats + ("unmetered" to JsonPrimitive(1))).reportedUsageOnly())
        assertTrue(JsonObject(stats + ("uncertain" to JsonPrimitive(1))).reportedUsageOnly())
        for (missing in listOf("input_tokens", "output_tokens")) {
            val partial = JsonObject(stats + (missing to JsonNull))
            assertNull(WalletMetric.Usage.formatted(partial, Locale.US))
            assertTrue(partial.reportedUsageOnly())
        }
        val zero = json("requests" to "1", "input_tokens" to "0", "output_tokens" to "0")
        assertEquals("0", WalletMetric.Usage.formatted(zero, Locale.US))
        assertFalse(zero.reportedUsageOnly())
        assertNull(WalletMetric.Money.amount(zero))
        assertFalse(json("requests" to "0").reportedUsageOnly())
    }

    @Test fun unattributedRequestsRemainVisibleInKeyGrouping() {
        val data = wireJson.parseToJsonElement("""
            {"group_by":"key","series":[{"date":"2026-12-01","requests":2,"completed":2,"unmetered":1,"cost_micro":5000}],
             "groups":[{"id":"key_1","label":"Work","series":[{"date":"2026-12-01","requests":1,"completed":1,"unmetered":0,"cost_micro":5000}]}]}
        """).jsonObject
        val groups = data.dailySeries()
        val unknown = groups.last().points.getValue(LocalDate.parse("2026-12-01"))
        assertEquals("", groups.last().label)
        assertEquals("1", unknown.text("requests"))
        assertNull(unknown.cost())
        assertTrue(unknown["input_tokens"] is JsonNull)
        assertTrue(unknown["output_tokens"] is JsonNull)
    }

    @Test fun unattributedZeroIsKnownWhenNoAttributedRowReportedIt() {
        val data = wireJson.parseToJsonElement("""
            {"group_by":"key","series":[
                {"date":"2026-12-01","requests":2,"input_tokens":0,"output_tokens":0},
                {"date":"2026-12-02","requests":2,"input_tokens":0,"output_tokens":0}
            ],
             "groups":[{"id":"key_1","label":"Work","series":[
                 {"date":"2026-12-01","requests":1,"input_tokens":null,"output_tokens":null},
                 {"date":"2026-12-02","requests":1,"input_tokens":0,"output_tokens":0}
             ]}]}
        """).jsonObject
        val unattributed = data.dailySeries().last().points
        assertEquals("0", WalletMetric.Usage.formatted(unattributed.getValue(LocalDate.parse("2026-12-01")), Locale.US))
        assertNull(WalletMetric.Usage.amount(unattributed.getValue(LocalDate.parse("2026-12-02"))))
    }

    @Test fun statementKeepsSelectedAppsAndUsesExclusiveUtcEnd() {
        val period = parseStatementPeriod("2026-12-01", "2026-12-06")!!
        val body = statementBody(period, WalletScope("project", "研究 / Demo"), setOf("app_b", "app_a"), true, "ja", "day", " draft ")
        assertEquals("2026-12-07", body.obj("period").text("to"))
        assertEquals(listOf("app_a", "app_b"), body["app_ids"]!!.jsonArray.map { it.jsonPrimitive.content })
        assertEquals(listOf("pdf", "csv"), body["formats"]!!.jsonArray.map { it.jsonPrimitive.content })
        assertEquals("draft", body.text("user_label"))
        assertTrue(walletPath("/v1/me/usage", "project" to "研究 & Demo").contains("%26"))
        assertNull(parseStatementPeriod("2026-12-02", "2026-12-01"))
    }

    @Test fun statementFileRequiresMatchingSizeAndDigest() {
        val bytes = "abc".encodeToByteArray()
        val metadata = json("bytes" to "3", "sha256" to "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        assertTrue(matchesStatementFile(bytes, metadata))
        assertFalse(matchesStatementFile("abx".encodeToByteArray(), metadata))
        assertFalse(matchesStatementFile(bytes, json("bytes" to "4", "sha256" to metadata.text("sha256"))))
        assertFalse(matchesStatementFile(bytes, null))
    }

    @Test(expected = IllegalArgumentException::class)
    fun statementRequiresAnExplicitAppSelection() {
        statementBody(parseStatementPeriod("2026-12-01", "2026-12-01")!!, WalletScope("all"), emptySet(), false, "en", "request", "")
    }
}
