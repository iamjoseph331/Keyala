package io.keyala.android

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.JsonPrimitive
import java.time.Instant
import org.junit.Assert.*
import org.junit.Test

class AgentRequestDecisionTest {
    private fun request(status: String = "pending", kind: String? = "app"): JsonObject = buildJsonObject {
        put("id", "req_1")
        put("status", status)
        if (kind != null) put("grant_kind", kind)
    }

    private fun agentRequest(payload: String = "hello") = buildJsonObject {
        put("id", "req_agent")
        put("status", "pending")
        put("grant_id", "gr_agent")
        put("grant_kind", "agent")
        put("vendor", "gemini")
        put("model", "gemini-2.5-flash")
        put("estimated_usd", JsonPrimitive("0.07"))
        put("client_label", "Fixture")
        put("purged", false)
        put("payload", buildJsonObject { put("prompt", payload) })
    }

    private fun agentGrant(expires: String = "2027-01-01T00:00:00Z") = buildJsonObject {
        put("id", "gr_agent")
        put("kind", "agent")
        put("revoked_at", "")
        put("policy", buildJsonObject { put("mode", "ask"); put("expires_at", expires) })
    }

    private suspend fun validateAgent(
        reviewed: JsonObject = agentRequest(),
        currentEpoch: () -> Long = { 1L },
        stillCurrent: () -> Boolean = { true },
        latestRequest: suspend () -> JsonObject? = { agentRequest() },
        latestGrant: suspend (String) -> JsonObject? = { agentGrant() },
        now: () -> Instant = { Instant.parse("2026-12-12T00:00:00Z") },
        verify: suspend () -> Boolean = { true },
    ) = requestDecisionSnapshotAfterVerification(
        reviewedRequest = reviewed,
        expectedSessionEpoch = 1L,
        currentSessionEpoch = currentEpoch,
        approve = true,
        verify = verify,
        stillCurrent = stillCurrent,
        latestRequest = latestRequest,
        latestAgentGrant = latestGrant,
        now = now,
    )

    @Test fun agentApprovalRequiresFreshSameRequestPayloadSessionSelectionAndActiveGrant() = runBlocking {
        assertNotNull(validateAgent())
        assertNull(validateAgent(latestRequest = { agentRequest(payload = "changed") }))
        assertNull(validateAgent(latestRequest = { agentRequest().let { buildJsonObject { it.forEach { (k,v) -> put(k,v) }; put("status", "completed") } } }))
        assertNull(validateAgent(latestGrant = { null }))
        assertNull(validateAgent(latestGrant = { buildJsonObject { put("id", "gr_agent"); put("kind", "app"); put("policy", buildJsonObject { put("expires_at", "2027-01-01T00:00:00Z") }) } }))
        assertNull(validateAgent(latestGrant = { agentGrant("2026-12-12T00:00:00Z") }))
        assertNull(validateAgent(latestGrant = { agentGrant().let { buildJsonObject { it.forEach { (k,v) -> put(k,v) }; put("revoked_at", "now") } } }))
        assertNull(validateAgent(currentEpoch = { 2L }))
        assertNull(validateAgent(stillCurrent = { false }))
        assertNull(validateAgent(latestRequest = { agentRequest().let { changed -> buildJsonObject { changed.forEach { (key, value) -> put(key, value) }; put("grant_kind", "app") } } }))
    }

    @Test fun selectionChangeAndDeadlineDuringFreshReadsBlockApprove() = runBlocking {
        val beganGrantRead = CompletableDeferred<Unit>()
        val finishGrantRead = CompletableDeferred<JsonObject?>()
        var selected = true
        val pending = async {
            validateAgent(
                stillCurrent = { selected },
                latestGrant = { beganGrantRead.complete(Unit); finishGrantRead.await() },
            )
        }
        beganGrantRead.await()
        selected = false
        finishGrantRead.complete(agentGrant())
        assertNull(pending.await())

        var epoch = 1L
        val sessionSwitchDuringRequestRead = validateAgent(
            currentEpoch = { epoch },
            latestRequest = { epoch = 2L; agentRequest() },
        )
        assertNull(sessionSwitchDuringRequestRead)

        var now = Instant.parse("2026-12-12T00:00:00Z")
        val expiredAfterRequestRead = validateAgent(
            latestRequest = { now = Instant.parse("2027-01-01T00:00:01Z"); agentRequest() },
            now = { now },
        )
        assertNull(expiredAfterRequestRead)
    }

    @Test fun missingPayloadBlocksApprovalForAgentAndUnknownGrantKinds() = runBlocking {
        val kinds: List<String?> = listOf("agent", "unknown", null)
        for (kind in kinds) {
            var verifyCalls = 0
            var requestReads = 0
            var grantReads = 0
            val reviewed = buildJsonObject {
                put("id", "req_unknown")
                put("status", "pending")
                put("grant_id", "gr_agent")
                if (kind != null) put("grant_kind", kind)
                else put("grant_kind", JsonNull)
                put("payload", JsonNull)
            }
            val result = requestDecisionSnapshotAfterVerification(
                reviewedRequest = reviewed,
                expectedSessionEpoch = 1,
                currentSessionEpoch = { 1 },
                approve = true,
                verify = { verifyCalls++; true },
                stillCurrent = { true },
                latestRequest = { requestReads++; reviewed },
                latestAgentGrant = { grantReads++; agentGrant() },
            )
            assertNull("kind=$kind", result)
            assertEquals(0, verifyCalls)
            assertEquals(0, requestReads)
            assertEquals(0, grantReads)
        }
    }

    @Test fun rechecksLatestRequestAfterVerification() = runBlocking {
        val changedValues = listOf<JsonObject?>(
            null,
            buildJsonObject { put("id", "req_2"); put("status", "pending") },
            request("expired"), request("denied"), request("completed"),
        )
        for (changed in changedValues) {
            val verified = CompletableDeferred<Boolean>()
            val entered = CompletableDeferred<Unit>()
            var latest: JsonObject? = request()
            val decision = async {
                requestDecisionRequestAfterVerification(
                    id = "req_1", approve = true,
                    verify = { entered.complete(Unit); verified.await() },
                    stillCurrent = { true }, latestRequest = { latest },
                )
            }
            entered.await()
            latest = changed
            verified.complete(true)
            assertNull(decision.await())
        }
    }

    @Test fun rejectsNullWrongIdExpiredDeniedAndCompletedLatestValues() = runBlocking {
        val values = listOf<JsonObject?>(
            null,
            buildJsonObject { put("id", "req_2"); put("status", "pending") },
            request("expired"), request("denied"), request("completed"),
        )
        for (latest in values) {
            val result = requestDecisionRequestAfterVerification("req_1", true, { true }, { true }, { latest })
            assertNull(result)
        }
        assertNotNull(requestDecisionRequestAfterVerification("req_1", true, { true }, { true }, { request() }))
    }

    @Test fun failedAuthenticationCancellationAndChangedContextBlockDecision() = runBlocking {
        assertNull(requestDecisionRequestAfterVerification("req_1", true, { false }, { true }, { request() }))
        assertNull(requestDecisionRequestAfterVerification("req_1", true, { true }, { false }, { request() }))
        val cancelled = async {
            requestDecisionRequestAfterVerification("req_1", true, { throw CancellationException("cancelled") }, { true }, { request() })
        }
        try {
            cancelled.await()
            fail("verification cancellation must propagate")
        } catch (_: CancellationException) {
            // Expected: no request decision is issued after cancelled authentication.
        }
    }

    @Test fun selectionAndGrantKindAreReadAgainAfterVerification() = runBlocking {
        val entered = CompletableDeferred<Unit>()
        val verified = CompletableDeferred<Boolean>()
        var selected = true
        var latest: JsonObject? = request(kind = "app")
        val decision = async {
            requestDecisionRequestAfterVerification(
                "req_1", true,
                verify = { entered.complete(Unit); verified.await() },
                stillCurrent = { selected }, latestRequest = { latest },
            )
        }
        entered.await()
        latest = request(kind = "agent")
        verified.complete(true)
        assertFalse(decision.await()!!.requestAllowsTrust())

        val enteredAgain = CompletableDeferred<Unit>()
        val verifiedAgain = CompletableDeferred<Boolean>()
        val staleSelection = async {
            requestDecisionRequestAfterVerification(
                "req_1", true,
                verify = { enteredAgain.complete(Unit); verifiedAgain.await() },
                stillCurrent = { selected }, latestRequest = { request() },
            )
        }
        enteredAgain.await()
        selected = false
        verifiedAgain.complete(true)
        assertNull(staleSelection.await())
    }

    @Test fun trustUsesLatestRequestKindAndFailsClosed() = runBlocking {
        val latestKinds = listOf("agent", "unknown", "", null)
        for (kind in latestKinds) {
            val latest = request(kind = kind)
            val checked = requestDecisionRequestAfterVerification("req_1", true, { true }, { true }, { latest })
            assertNotNull(checked)
            assertFalse("kind=$kind", checked!!.requestAllowsTrust())
        }
        val nullKind = buildJsonObject { put("id", "req_1"); put("status", "pending"); put("grant_kind", JsonNull) }
        val checkedNull = requestDecisionRequestAfterVerification("req_1", true, { true }, { true }, { nullKind })
        assertFalse(checkedNull!!.requestAllowsTrust())
        val app = request(kind = "app")
        assertTrue(requestDecisionRequestAfterVerification("req_1", true, { true }, { true }, { app })!!.requestAllowsTrust())
    }
}
