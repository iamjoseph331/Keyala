package io.keyala.android

import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Test
import java.time.LocalDate

class WalletTest {
    @Test fun selectsOnlyActiveKeysForFrozenBillingVendor() {
        val direct = json("id" to "direct", "vendor" to "openai", "status" to "active")
        val routed = json("id" to "routed", "vendor" to "openrouter", "status" to "active")
        val removed = json("id" to "removed", "vendor" to "openrouter", "status" to "removed")
        val preview = json("vendor" to "openai", "billing_vendor" to "openrouter")
        assertEquals(listOf(routed), eligibleKeys(listOf(direct, routed, removed), preview.billingVendor()))
    }

    @Test fun usageChartPreservesMissingDatesAndKnownZero() {
        val data = wireJson.parseToJsonElement("""
            {"group_by":"vendor","groups":[
                {"id":"openai","series":[
                    {"date":"2026-12-01","requests":1,"cost_micro":3000000},
                    {"date":"2026-12-02","requests":1,"cost_micro":null},
                    {"date":"2026-12-03","requests":0,"cost_micro":null},
                    {"date":"2026-12-04","requests":1,"cost_micro":0}
                ]},
                {"id":"anthropic","series":[{"date":"2026-12-01","requests":1,"cost_micro":2000000}]}
            ]}
        """).jsonObject
        val window = parseStatementPeriod("2026-12-01", "2026-12-04")!!
        val series = data.dailySeries()
        val stacks = walletChart(series, window)
        assertEquals(listOf(ChartBand(0f, 3f), null, null, ChartBand(0f, 0f)), stacks[0])
        assertEquals(listOf(ChartBand(3f, 5f), null, null, null), stacks[1])
        assertTrue(LocalDate.parse("2026-12-02") in series.first().points)
        assertFalse(LocalDate.parse("2026-12-03") in series.first().points)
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
