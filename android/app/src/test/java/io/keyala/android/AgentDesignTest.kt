package io.keyala.android

import java.time.Instant
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.*
import org.junit.Test

class AgentDesignTest {
    @Test fun agentApprovalRequiresVisibleUnpurgedPayload() {
        assertTrue(buildJsonObject { put("payload", buildJsonObject { put("prompt", "hello") }) }.agentRequestHasPayload())
        assertFalse(buildJsonObject { put("payload", JsonNull) }.agentRequestHasPayload())
        assertFalse(buildJsonObject { put("payload", buildJsonObject {}); put("purged", true) }.agentRequestHasPayload())
        assertFalse(buildJsonObject {}.agentRequestHasPayload())
    }
    @Test fun explicitNullActualCostFallsBackToEstimate() {
        val estimate = kotlinx.serialization.json.JsonPrimitive("0.07")
        assertEquals(estimate, actualOrEstimatedCost(JsonNull, estimate))
        assertEquals(estimate, actualOrEstimatedCost(null, estimate))
        val actual = kotlinx.serialization.json.JsonPrimitive("0.04")
        assertEquals(actual, actualOrEstimatedCost(actual, estimate))
    }
    private fun grant(id: String = "gr_1", expires: String = "2027-01-01T00:00:00Z", kind: String = "agent", revoked: String = "") = buildJsonObject {
        put("id", id)
        put("kind", kind)
        put("revoked_at", revoked)
        put("policy", buildJsonObject { put("mode", "ask"); put("expires_at", expires) })
    }

    @Test fun agentAccessExposesOnlyApprovedModesAndBuildsExpectedRequests() {
        assertEquals(listOf("once", "count", "budget"), agentAccessModes)
        assertNull(agentPolicyRequest("once", "", isRequest = true))
        assertEquals("ask", agentPolicyRequest("once", "", isRequest = false)!!.text("mode"))
        assertEquals(4, agentPolicyRequest("count", "4", isRequest = true)!!["remaining_count"]!!.toString().toInt())
        assertEquals("1.25", agentPolicyRequest("budget", "1.25", isRequest = false)!!["remaining_usd"]!!.toString())
        assertEquals("0", agentPolicyRequest("count", "0", isRequest = false)!!["remaining_count"]!!.toString())
        assertEquals("0", agentPolicyRequest("budget", "0", isRequest = false)!!["remaining_usd"]!!.toString())
        assertTrue(runCatching { agentPolicyRequest("count", "0", isRequest = true) }.isFailure)
        assertTrue(runCatching { agentPolicyRequest("budget", "0.06", isRequest = true, minimumBudget = "0.07") }.isFailure)
        assertEquals("0.07", agentPolicyRequest("budget", "0.07", isRequest = true, minimumBudget = "0.07")!!["remaining_usd"]!!.toString())
        assertTrue(runCatching { agentPolicyRequest("budget", "10000.01", isRequest = false) }.isFailure)
        assertTrue(runCatching { agentPolicyRequest("trust", "1", isRequest = true) }.isFailure)
        assertTrue(runCatching { agentPolicyRequest("count", "1.5", isRequest = true) }.isFailure)
    }

    @Test fun grantEndAndPairCommandFailClosedForUnknownOrUnsafeData() {
        val now = Instant.parse("2026-12-12T00:00:00Z")
        assertTrue(agentGrantActive(grant(), now))
        assertFalse(agentGrantActive(grant(expires = "2026-12-11T23:59:59Z"), now))
        assertFalse(agentGrantActive(grant(kind = "app"), now))
        assertFalse(agentGrantActive(grant(revoked = "2026-12-11T00:00:00Z"), now))
        assertEquals("keyala-agent pair --vendor gemini", agentPairCommand("gemini"))
        assertNull(agentPairCommand("gemini;touch"))
        assertNull(agentPairCommand("future vendor"))
    }

    @Test fun postAuthValidationReloadsAndRechecksSelectionAndDeadline() = runBlocking {
        var now = Instant.parse("2026-12-12T00:00:00Z")
        var selected = true
        var loads = 0
        val latest = revalidateAgentGrantAfterAuth(
            id = "gr_1",
            verify = { true },
            stillSelected = { selected },
            loadLatest = { loads++; grant() },
            now = { now },
        )
        assertEquals("gr_1", latest?.text("id"))
        assertEquals(1, loads)

        selected = false
        val stale = revalidateAgentGrantAfterAuth("gr_1", { true }, { selected }, { loads++; grant() }, { now })
        assertNull(stale)
        assertEquals(1, loads)

        selected = true
        val expiredDuringAuth = revalidateAgentGrantAfterAuth(
            id = "gr_1",
            verify = { now = Instant.parse("2027-01-01T00:00:01Z"); true },
            stillSelected = { selected },
            loadLatest = { grant() },
            now = { now },
        )
        assertNull(expiredDuringAuth)

        val wrongKind = revalidateAgentGrantAfterAuth("gr_1", { true }, { true }, { grant(kind = "unknown") }, { now })
        assertNull(wrongKind)
        val wrongId = revalidateAgentGrantAfterAuth("gr_1", { true }, { true }, { grant(id = "gr_2") }, { now })
        assertNull(wrongId)
    }

    @Test fun invalidatedSelectionDuringFreshLoadBlocksMutationCandidate() = runBlocking {
        val started = CompletableDeferred<Unit>()
        val finishLoad = CompletableDeferred<JsonObject?>()
        var selected = true
        val check = async {
            revalidateAgentGrantAfterAuth(
                id = "gr_1", verify = { true }, stillSelected = { selected },
                loadLatest = { started.complete(Unit); finishLoad.await() },
            )
        }
        started.await()
        selected = false
        finishLoad.complete(grant())
        assertNull(check.await())
    }
}
