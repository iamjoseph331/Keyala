package io.keyala.android

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Test
import java.util.Locale

class RedesignTest {
    private val app = json("id" to "demo", "grant_kind" to "app", "status" to "pending")
    private val sponsored = buildJsonObject {
        app.forEach { (k, v) -> put(k, v) }
        put("coupon", json("batch_id" to "batch", "status" to "active"))
    }

    @Test fun scopesAndActionsMatchTheReviewedGrant() {
        assertEquals(listOf("once", "count", "budget", "trust"), app.reviewModes())
        assertEquals(listOf("once", "count", "budget"), json("grant_kind" to "agent").reviewModes())
        assertEquals(listOf("once"), sponsored.reviewModes())
        assertTrue(json().reviewModes().isEmpty())
        assertTrue(json("grant_kind" to "other").reviewModes().isEmpty())
        assertEquals(listOf(R.string.flow_allow, R.string.flow_calls, R.string.flow_limit, R.string.flow_trusted),
            app.reviewModes().map(::allowLabel))
    }

    @Test fun disappearingCouponStopsApprovalAfterUnlock() = runTest {
        var verified = false
        assertNull(requestDecisionSnapshotAfterVerification(sponsored, 1L, { 1L }, true,
            { verified = true; true }, { true }, { app }, { null }))
        assertTrue(verified)
    }

    @Test fun absentMetricsHaveNoNumericFallback() {
        WalletMetric.entries.forEach { assertEquals("—", it.formatted(json(), Locale.US) ?: "—") }
    }

    @Test fun reorderingDoesNotDiscardConcealedProviders() {
        val saved = ProviderList(concealed = setOf("anthropic"))
        val moved = saved.moveVisible(listOf("openai", "openrouter"), 0, 1)
        assertEquals(listOf("openrouter", "openai", "anthropic"), moved.order)
        assertEquals(saved.concealed, moved.concealed)
    }
}
