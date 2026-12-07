package io.keyala.android

import kotlinx.coroutines.*
import kotlinx.serialization.json.*
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.*
import org.junit.Test
import java.util.concurrent.TimeUnit

class ContractTest {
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
