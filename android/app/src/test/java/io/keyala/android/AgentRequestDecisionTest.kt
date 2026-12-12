package io.keyala.android

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.*
import org.junit.Test

class AgentRequestDecisionTest {
    private fun request(status: String = "pending", kind: String? = "app"): JsonObject = buildJsonObject {
        put("id", "req_1")
        put("status", status)
        if (kind != null) put("grant_kind", kind)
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
