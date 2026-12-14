package io.keyala.android

import kotlinx.coroutines.*
import kotlinx.serialization.json.*
import okhttp3.ResponseBody.Companion.toResponseBody
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.*
import org.junit.Test
import java.util.concurrent.TimeUnit

class ContractTest {
    @Test fun blockedCoverageAndReviewNotes() {
        fun row(raw: String) = wireJson.parseToJsonElement(raw).jsonObject
        assertNull(row("{}").blockedCalls())
        val empty = row("""{"blocked_30d":{"since":"2026-12-12T01:02:03Z","total":0,"by_reason":{}}}""")
        assertEquals(0L, empty.blockedCalls()?.total)
        val stats = row("""{"blocked_30d":{"since":"2026-12-12T01:02:03Z","total":3,"by_reason":{"cost_over_limit":3,"bad":null}}}""").blockedCalls()!!
        assertEquals("2026-12-12T01:02:03Z", stats.since.toString())
        assertEquals(mapOf("cost_over_limit" to 3L), stats.byReason)
        assertEquals(R.string.blocked_cost_over_limit, blockedReason("cost_over_limit"))
        assertNull(blockedReason("future"))
        val request = row("""{"status":"uncertain","decided_source":"policy","uncertain_reason":"timeout","review":{"verdict":"executed"}}""")
        assertEquals(listOf(R.string.records_policy, R.string.records_timeout, R.string.records_executed), request.recordNotes())
        assertEquals("uncertain", request.text("status"))
        assertTrue(row("""{"status":"failed","decided_source":"unknown","review":{"verdict":"executed"}}""").recordNotes().isEmpty())
    }

    @Test fun manualPairingPreservesServerAndCouponCase() {
        val server = "https://app.keyala.io"
        val foreign = "https://staging.keyala.io/connect/KY-AB12"
        val coupon = "KC-AbCdEfGhIjKlMnOpQrStUv"
        assertEquals("", editedPairingCode("", server))
        assertEquals("KY-AB12", editedPairingCode("KY-ky-ab 12", server))
        assertEquals("KY-AB12CD34", editedPairingCode("KY-$server/connect/KY-ab12cd34", server))
        assertEquals(foreign, editedPairingCode("KY-$foreign", server))
        assertNull(pairingCode(editedPairingCode("KY-$foreign", server)))
        assertEquals(coupon, couponCode(editedPairingCode("KY-$coupon", server), server))
    }

    @Test fun unreadIsOnlyUnopenedPending() {
        val rows = listOf("pending", "pending", "denied", "expired", "completed", "failed").mapIndexed { id, status ->
            json("id" to "$id", "status" to status)
        }
        assertEquals(2, unreadCount(rows, emptySet()))
        assertEquals(1, unreadCount(rows, setOf("0")))
        assertNull(unreadLabel(unreadCount(rows, setOf("0", "1"))))
        assertEquals("99", unreadLabel(99))
        assertEquals("99+", unreadLabel(100))
    }

    @Test fun agentPairingAcceptsOnlyFourOrEightCharacters() {
        val server = "https://app.keyala.io"
        for (code in listOf("KY-AB12", "KY-AB12CD34")) {
            assertEquals(code, pairingCode(" ${code.lowercase()} "))
            for (prefix in listOf("keyala://connect/", "$server/connect/")) {
                assertEquals(ReviewLink("connect", code), reviewLink(prefix + code.lowercase(), server))
            }
        }
        for (code in listOf("KY-123", "KY-12345", "KY-1234567", "KY-123456789", "KY-AB12_CD3", "KY-AB12CD34/", "KY-%41B12CD34")) {
            assertNull(pairingCode(code))
            assertNull(reviewLink("keyala://connect/$code", server))
        }
    }
    @Test fun agentPreviewAndGrantKeepIdentityAndUnknownVendors() {
        val preview = wireJson.parseToJsonElement("""{"kind":"agent","client_label":"My computer","vendor":"gemini","requires_ask":true,"app":{"name":"Local agent"}}""").jsonObject
        assertTrue(preview.isAgent())
        assertTrue(preview.flag("requires_ask"))
        assertEquals("My computer", preview.text("client_label"))
        assertEquals("Google Gemini", providerTitle(preview.text("vendor")))
        val now = java.time.Instant.parse("2026-12-10T00:00:00Z")
        for (vendor in listOf("gemini", "future_vendor")) {
            val grants = wireJson.parseToJsonElement("""[{"id":"gr_agent","kind":"agent","client_label":"My computer","vendor":"$vendor","app":{"id":"app_local_agent","name":"Local agent"},"policy":{"mode":"count","remaining_count":3,"expires_at":"2026-12-11T00:00:00Z"}}]""").objects()
            val grant = grants.single()
            assertTrue(grant.isAgent())
            assertEquals("My computer", grant.text("client_label"))
            assertEquals(if (vendor == "gemini") "Google Gemini" else vendor, providerTitle(grant.text("vendor")))
            assertEquals(1440L, grant.agentEndMinutes(now))
            assertEquals(0L, grant.agentEndMinutes(now.plusSeconds(86400)))
            assertEquals(0L, grant.agentEndMinutes(now.plusSeconds(86401)))
            assertEquals(1L, grant.agentEndMinutes(now.plusSeconds(86399)))
        }
        assertNull(buildJsonObject {}.agentEndMinutes(now))
        assertFalse(buildJsonObject {}.isAgent())
    }

    @Test fun agentRemainingHoursNeverRoundUp() {
        val now = java.time.Instant.parse("2026-12-10T00:00:00Z")
        val grant = buildJsonObject { put("policy", buildJsonObject { put("expires_at", now.plusSeconds(61 * 60).toString()) }) }
        assertEquals(61L, grant.agentEndMinutes(now))
        assertEquals(1L, grant.agentEndHours(now))
        assertEquals(1L, grant.agentEndHours(now.minusSeconds(58 * 60 + 59)))
        assertEquals(0L, grant.agentEndHours(now.plusSeconds(120)))
    }

    @Test fun requestIdentityDoesNotDependOnLoadedGrants() {
        for (kind in listOf("agent", "app", "unknown")) {
            val request = wireJson.parseToJsonElement("""{"grant_id":"unloaded_grant","grant_kind":"$kind","client_label":"My computer","vendor":"openai"}""").jsonObject
            assertEquals(kind == "agent", request.isAgentRequest())
            assertEquals(kind == "app", request.requestAllowsTrust())
            assertEquals("My computer", request.text("client_label"))
        }
        val legacy = wireJson.parseToJsonElement("""{"grant_id":"unloaded_grant","vendor":"gemini"}""").jsonObject
        assertFalse(legacy.requestAllowsTrust())
        assertTrue(json("grant_kind" to "app").requestAllowsTrust())
        assertFalse(json("grant_kind" to "").requestAllowsTrust())
        assertFalse(buildJsonObject { put("grant_kind", buildJsonObject {}) }.requestAllowsTrust())
        assertFalse(buildJsonObject { put("grant_kind", JsonNull) }.requestAllowsTrust())
        assertFalse(legacy.isAgentRequest())
    }

    @Test fun reviewSelectionRejectsOldResultAndOldApproval() {
        val selected = ReviewSelection<String>()
        val a = selected.select("A")
        assertTrue(selected.matches("A", a))
        val b = selected.select("B")
        assertFalse(selected.matches("A", a))
        assertFalse(selected.matches("B", a))
        assertTrue(selected.matches("B", b))
        selected.select(null)
        assertFalse(selected.matches("B", b))
        selected.select("B")
        assertFalse(selected.matches("B", b))
    }
    @Test fun originsAreCanonicalAndFailClosed() {
        assertEquals("https://app.keyala.io", canonicalOrigin(" https://APP.keyala.io:443/ ", false))
        assertEquals("https://own.example:8443", canonicalOrigin("https://own.example:8443", false))
        assertEquals("http://10.0.2.2:8091", canonicalOrigin("http://10.0.2.2:8091", true))
        listOf("http://app.keyala.io", "https://user:secret@app.keyala.io", "https://app.keyala.io/path", "https://app.keyala.io?server=evil", "https://app.keyala.io#fragment", "https://app.keyala.io:99999", "file:///etc/passwd").forEach {
            assertTrue(it, runCatching { canonicalOrigin(it, false) }.isFailure)
        }
        assertTrue(runCatching { canonicalOrigin("http://evil.example", true) }.isFailure)
        assertTrue(runCatching { ApiClient("http://evil.example") }.isFailure)
    }
    @Test fun linksCannotChooseOrConfuseServer() {
        val server = "https://app.keyala.io"
        assertEquals(ReviewLink("connect", "KY-ABCD"), reviewLink("https://app.keyala.io/connect/KY-ABCD", server))
        assertEquals(ReviewLink("login", "wl_abc"), reviewLink("keyala://login/wl_abc", server))
        assertEquals(ReviewLink("enroll", "en_abc"), reviewLink("keyala://enroll/en_abc", server))
        listOf("https://evil.example/connect/KY-ABCD", "https://staging.keyala.io/connect/KY-ABCD", "https://app.keyala.io/connect/%2F..", "keyala://login:443/wl_abc", "keyala://connect/KY-ABCD?server=evil", "https://app.keyala.io/connect/KY-ABCD/extra", "https://user@app.keyala.io/connect/KY-ABCD").forEach {
            assertNull(it, reviewLink(it, server))
        }
    }
    @Test fun moneyAndPayloadKeepExactIntegers() {
        val objectValue = wireJson.parseToJsonElement("{\"id\":9007199254740993,\"actual_usd\":null,\"estimated_usd\":0.000001}").jsonObject
        assertTrue(objectValue.toString().contains("9007199254740993"))
        assertEquals("—", money(objectValue["actual_usd"]))
        assertEquals("$0.000001", money(objectValue["estimated_usd"]))
    }
    @Test fun policyValidatesBeforeAnyCall() {
        assertEquals("ask", policy("ask", "").text("mode"))
        assertEquals(5, policy("count", "5")["remaining_count"]!!.jsonPrimitive.int)
        assertEquals("1.25", policy("budget", "1.25")["remaining_usd"]!!.jsonPrimitive.content)
        listOf("", "0", "-1", "NaN", "Infinity", "1000001", "0.5").forEach { assertTrue(it, runCatching { policy("count", it) }.isFailure) }
        assertTrue(runCatching { policy("unknown", "1") }.isFailure)
    }
    @Test fun authResponseToleratesAdditiveContractFields() {
        val session = wireJson.decodeFromString<StoredSession>("{\"session_token\":\"test\",\"scope\":\"app\",\"user\":{\"id\":\"u\",\"email\":\"test@example.invalid\",\"auth_provider\":\"google\",\"future\":true}}")
        assertEquals("google", session.user.auth_provider)
    }
    @Test fun agentPolicyErrorsKeepServerMessages() = runBlocking {
        for (code in listOf("trust_not_allowed", "policy_not_allowed_yet")) {
            val http = okhttp3.OkHttpClient.Builder().addInterceptor { chain ->
                okhttp3.Response.Builder().request(chain.request()).protocol(okhttp3.Protocol.HTTP_1_1)
                    .code(400).message("Bad Request")
                    .body("""{"error":{"type":"$code","message":"Choose an allowed policy."}}""".toResponseBody())
                    .build()
            }.build()
            val api = ApiClient("https://example.invalid", "fake-test-session", http)
            val failure = runCatching { api.call("PATCH", "/v1/me/grants/gr_agent") }.exceptionOrNull() as ApiException
            assertEquals(code, failure.code)
            assertEquals("Choose an allowed policy.", failure.message)
        }
    }
    @Test fun mutationsDoNotFollowRedirectsOrRetry() = runBlocking {
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setResponseCode(307).setHeader("Location", "/v1/me/stop-all").setBody("{}"))
            server.start()
            val api = ApiClient(server.url("/").toString(), "fake-test-session")
            val failure = runCatching { api.call("POST", "/v1/me/logout") }.exceptionOrNull()
            assertTrue(failure is ApiException)
            assertEquals(307, (failure as ApiException).status)
            assertEquals(1, server.requestCount)
            val request = server.takeRequest(1, TimeUnit.SECONDS)!!
            assertEquals("Bearer fake-test-session", request.getHeader("Authorization"))
            assertEquals("{}", request.body.readUtf8())
        }
    }
    @Test fun statementDownloadKeepsServerBytesAndCredentialBoundary() = runBlocking {
        MockWebServer().use { server ->
            val bytes = byteArrayOf(0xef.toByte(), 0xbb.toByte(), 0xbf.toByte(), 0x61, 0x0d, 0x0a)
            server.enqueue(MockResponse().setHeader("Content-Type", "text/csv; charset=utf-8")
                .setBody(okio.Buffer().write(bytes)))
            server.enqueue(MockResponse().setResponseCode(302).setHeader("Location", "https://example.invalid/file"))
            server.start()
            val api = ApiClient(server.url("/").toString(), "fake-test-session")
            val path = "/v1/me/statements/stm_local/files/csv"
            assertArrayEquals(bytes, api.download(path, "text/csv"))
            val request = server.takeRequest(1, TimeUnit.SECONDS)!!
            assertEquals(path, request.path)
            assertEquals("Bearer fake-test-session", request.getHeader("Authorization"))
            assertEquals("text/csv", request.getHeader("Accept"))
            val failure = runCatching { api.download(path, "text/csv") }.exceptionOrNull()
            assertEquals(302, (failure as ApiException).status)
            assertEquals(2, server.requestCount)
            assertTrue(runCatching { api.download("/v1/me/statements/../files/csv", "text/csv") }.isFailure)
        }
    }
    @Test fun cancellationCancelsPendingNetworkResult() = runBlocking {
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setBody("{\"status\":\"completed\"}").setBodyDelay(2, TimeUnit.SECONDS))
            server.start()
            var result: JsonElement? = null
            val job = launch { result = ApiClient(server.url("/").toString()).call("GET", "/v1/me/requests/test") }
            withContext(Dispatchers.IO) { assertNotNull(server.takeRequest(2, TimeUnit.SECONDS)) }
            job.cancelAndJoin()
            assertNull(result)
            assertEquals(1, server.requestCount)
        }
    }
}
