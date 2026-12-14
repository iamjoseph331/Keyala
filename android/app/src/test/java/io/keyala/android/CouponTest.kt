package io.keyala.android

import kotlinx.coroutines.*
import kotlinx.coroutines.test.*
import kotlinx.serialization.json.*
import okhttp3.mockwebserver.*
import okhttp3.OkHttpClient
import org.junit.Assert.*
import org.junit.Test
import java.util.concurrent.TimeUnit

@OptIn(ExperimentalCoroutinesApi::class)
class CouponTest {
    @Test fun connectFundingIsExplicitAndBoundToPreview() {
        val auto = wireJson.parseToJsonElement("""{"kind":"app","vendor":"openai","key_billing_vendor":"openrouter",
          "coupon_auto_applied":true,"coupon":{"batch_id":"b"},"keys":[{"id":"k","vendor":"openrouter"},
          {"id":"other","vendor":"openai"},{"id":"k2","vendor":"openrouter"}]}""").jsonObject
        assertEquals(listOf("k", "k2"), auto.alternativeKeys().map { it.text("id") })
        val ask = json("mode" to "ask")
        val sponsored = auto.connectApproval(ask, "openai", null)
        assertEquals("b", sponsored.text("coupon_batch_id"))
        assertFalse("key_id" in sponsored)
        val own = auto.connectApproval(ask, "openrouter", "k2")
        assertEquals("k2", own.text("key_id"))
        assertFalse("coupon_batch_id" in own)
        val explicit = JsonObject(auto - "coupon_auto_applied")
        assertTrue(explicit.alternativeKeys().isEmpty())
        assertTrue(runCatching { explicit.connectApproval(ask, "openrouter", "k") }.isFailure)
    }

    private val code = "KC-AbCdEf0123456789_-abcd"
    private val coupon = """{"id":"cp_one","batch_id":"b_one","app":{"id":"app_one","name":"Paperplane"},"vendor":"openai","models":["gpt-test"],"remaining_usd":0.75,"expires_at":"2027-01-01T00:00:00Z","status":"active"}"""
    private fun offer(claimed: Boolean = false) = """{"batch_id":"b_one","app":{"id":"app_one","name":"Paperplane"},"vendor":"openai","models":["gpt-test"],"per_coupon_usd":2,"validity_days":7,"claim_deadline":"2027-01-01T00:00:00Z","claimable":true,"coupon":${if (claimed) coupon else "null"}}"""
    @Test fun linksKeepCaseAndRejectNormalizationAndOtherOrigins() {
        val origin = "https://app.keyala.io"
        assertEquals(code, couponCode(code, origin))
        assertEquals(code, couponCode("keyala://coupon/$code", origin))
        assertEquals(code, couponCode("$origin/coupon/$code", origin))
        assertNotEquals(code, couponCode(code.lowercase(), origin))
        for (raw in listOf(" $code", "$code ", "keyala://coupon/$code/", "$origin/coupon/$code?x=1", "$origin/coupon/$code#x", "$origin/coupon/${code.replace("A", "%41")}", "https://staging.keyala.io/coupon/$code", "https://evil.test/coupon/$code", "keyala://coupon:3/$code", "keyala://coupon//$code")) assertNull(raw, couponCode(raw, origin))
    }
    private suspend fun waitFor(predicate: () -> Boolean) = withTimeout(4000) { while (!predicate()) delay(10) }
    @Test fun signedOutCodeResumesAndClaimsWithoutPersonalKeysAndReopens() = runBlocking {
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setBody(offer()))
            server.enqueue(MockResponse().setBody(coupon).setBodyDelay(100, TimeUnit.MILLISECONDS))
            server.enqueue(MockResponse().setBody(offer(true)))
            server.start()
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
            try {
                val controller = CouponController(scope)
                val origin = server.url("/").toString()
                controller.bind(origin, null); controller.openCode(code)
                assertEquals(code, controller.state.value.code)
                assertEquals(0, server.requestCount)
                controller.close(); controller.bind(origin, "fake-session", true)
                waitFor { controller.state.value.preview != null && !controller.state.value.loading }
                assertTrue(controller.state.value.visible)
                controller.claim(); controller.claim()
                waitFor { !controller.state.value.claiming }
                assertEquals("cp_one", controller.state.value.preview!!.obj("coupon").text("id"))
                controller.openCode(code)
                waitFor { controller.state.value.preview?.obj("coupon")?.text("id") == "cp_one" }
                controller.claim(); delay(40)
                assertEquals(3, server.requestCount)
                assertEquals("GET", server.takeRequest().method)
                val mutation = server.takeRequest()
                assertEquals("/v1/me/coupons/$code/claim", mutation.path)
                assertEquals("POST", mutation!!.method)
                assertEquals("Bearer fake-session", mutation.getHeader("Authorization"))
                assertEquals("{}", mutation.body.readUtf8())
            } finally { scope.cancel() }
        }
    }
    @Test fun unknownClaimRecoversByGetWithoutAutomaticMutation() = runBlocking {
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setBody(offer()))
            server.enqueue(MockResponse().setResponseCode(503).setBody("{}"))
            server.enqueue(MockResponse().setBody(offer(true)))
            server.start()
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
            try {
                val controller = CouponController(scope)
                controller.bind(server.url("/").toString(), "fake-session")
                controller.openCode(code); waitFor { controller.state.value.preview != null && !controller.state.value.loading }
                controller.claim(); waitFor { !controller.state.value.claiming }
                assertTrue(controller.state.value.uncertain)
                controller.claim(); assertEquals(2, server.requestCount)
                controller.refresh(); waitFor { controller.state.value.preview != null && !controller.state.value.loading }
                assertFalse(controller.state.value.uncertain)
                assertEquals("cp_one", controller.state.value.preview!!.obj("coupon").text("id"))
                assertEquals(3, server.requestCount)
                assertEquals(listOf("GET", "POST", "GET"), (1..3).map { server.takeRequest().method })
            } finally { scope.cancel() }
        }
    }
    @Test fun logoutAndOriginSwitchDropEveryAccountValueAndLateRead() = runBlocking {
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setBody(offer(true)).setBodyDelay(150, TimeUnit.MILLISECONDS))
            server.start()
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
            try {
                val controller = CouponController(scope)
                controller.bind(server.url("/").toString(), "fake-a"); controller.openCode(code)
                withContext(Dispatchers.IO) { server.takeRequest(2, TimeUnit.SECONDS) }
                controller.bind(server.url("/").toString(), null)
                delay(200)
                assertEquals(CouponState(), controller.state.value)
                controller.bind("https://different.test", "fake-b")
                assertEquals(CouponState(signedIn = true), controller.state.value)
            } finally { scope.cancel() }
        }
    }
    @Test fun emptyListTerminalStatusesAndNetworkRetryAreReadOnly() = runBlocking {
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setBody("[]"))
            server.enqueue(MockResponse().setResponseCode(410).setBody("""{"error":{"type":"coupon_expired"}}"""))
            server.enqueue(MockResponse().setBody(offer(true)))
            server.start()
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
            try {
                val controller = CouponController(scope)
                controller.bind(server.url("/").toString(), "fake-session"); controller.openList()
                waitFor { !controller.state.value.loading }
                assertTrue(controller.state.value.coupons.isEmpty())
                controller.openCode(code); waitFor { !controller.state.value.loading }
                assertEquals("coupon_expired", controller.state.value.error)
                assertNull(controller.state.value.preview)
                controller.claim(); controller.refresh(); waitFor { controller.state.value.preview != null && !controller.state.value.loading }
                assertEquals(3, server.requestCount)
                assertEquals(listOf("GET", "GET", "GET"), (1..3).map { server.takeRequest().method })
            } finally { scope.cancel() }
        }
    }

    @Test fun terminalClaimErrorsStaySignedInAndNeverRetryMutation() = runBlocking {
        val cases = listOf(
            "coupon_expired" to 410,
            "coupon_revoked" to 410,
            "coupon_exhausted" to 402,
            "coupon_claim_limit" to 409,
            "mock_account_restricted" to 403,
        )
        for ((error, status) in cases) {
            MockWebServer().use { server ->
                server.enqueue(MockResponse().setBody(offer()))
                server.enqueue(MockResponse().setResponseCode(status).setBody("""{"error":{"type":"$error","message":"safe"}}"""))
                server.start()
                val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
                try {
                    val controller = CouponController(scope)
                    controller.bind(server.url("/").toString(), "fake-session")
                    controller.openCode(code)
                    waitFor { controller.state.value.preview != null && !controller.state.value.loading }
                    controller.claim()
                    waitFor { !controller.state.value.claiming }
                    assertEquals(error, controller.state.value.error)
                    assertTrue("$error must retain signed-in state", controller.state.value.signedIn)
                    assertNull("$error must invalidate the offer", controller.state.value.preview)
                    controller.claim()
                    delay(30)
                    assertEquals("$error must not automatically repeat POST", 2, server.requestCount)
                    assertEquals(listOf("GET", "POST"), (1..2).map { server.takeRequest().method })
                } finally { scope.cancel() }
            }
        }
    }

    @Test fun expiredCouponReturnedByIdempotentClaimAndReopenIsNotReissued() = runBlocking {
        val expired = coupon.replace("0.75", "0.12").replace("2027-01-01T00:00:00Z", "2026-01-01T00:00:00Z").replace("active", "expired")
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setBody(offer()))
            server.enqueue(MockResponse().setBody(expired))
            server.enqueue(MockResponse().setBody(offer(claimed = true).replace(coupon, expired)))
            server.start()
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
            try {
                val controller = CouponController(scope)
                controller.bind(server.url("/").toString(), "fake-session")
                controller.openCode(code)
                waitFor { controller.state.value.preview != null && !controller.state.value.loading }
                controller.claim()
                waitFor { !controller.state.value.claiming }
                assertEquals("expired", controller.state.value.preview!!.obj("coupon").text("status"))
                controller.openCode(code)
                waitFor { controller.state.value.preview?.obj("coupon")?.text("status") == "expired" && !controller.state.value.loading }
                controller.claim()
                delay(30)
                assertEquals(3, server.requestCount)
                assertEquals(listOf("GET", "POST", "GET"), (1..3).map { server.takeRequest().method })
            } finally { scope.cancel() }
        }
    }

    @Test fun accountSwitchDuringDelayedClaimCannotFillNewAccountState() = runBlocking {
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setBody(offer()))
            server.enqueue(MockResponse().setBody(coupon).setBodyDelay(250, TimeUnit.MILLISECONDS))
            server.start()
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
            try {
                val controller = CouponController(scope)
                val origin = server.url("/").toString()
                controller.bind(origin, "old-account")
                controller.openCode(code)
                waitFor { controller.state.value.preview != null && !controller.state.value.loading }
                assertEquals("GET", server.takeRequest(2, TimeUnit.SECONDS)!!.method)
                controller.claim()
                val mutation = withContext(Dispatchers.IO) { server.takeRequest(2, TimeUnit.SECONDS) }
                controller.bind(origin, "new-account")
                delay(300)
                assertTrue(controller.state.value.signedIn)
                assertNull(controller.state.value.preview)
                assertNull(controller.state.value.selected)
                assertTrue(controller.state.value.coupons.isEmpty())
                assertNull(controller.state.value.error)
                assertEquals(2, server.requestCount)
                assertEquals("POST", mutation!!.method)
                assertEquals("Bearer old-account", mutation.getHeader("Authorization"))
            } finally { scope.cancel() }
        }
    }

    @Test fun failedRefreshInvalidatesPreviouslyClaimablePreview() = runBlocking {
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setBody(offer()))
            server.enqueue(MockResponse().setResponseCode(503).setBody("{}"))
            server.start()
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
            try {
                val controller = CouponController(scope)
                controller.bind(server.url("/").toString(), "fake-session")
                controller.openCode(code)
                waitFor { controller.state.value.preview != null && !controller.state.value.loading }
                controller.refresh()
                waitFor { !controller.state.value.loading }
                assertNull(controller.state.value.preview)
                assertEquals("network_error", controller.state.value.error)
                controller.claim()
                delay(30)
                assertEquals(2, server.requestCount)
                assertEquals(listOf("GET", "GET"), (1..2).map { server.takeRequest().method })
            } finally { scope.cancel() }
        }
    }
    @Test fun failedListRefreshHidesStaleBalanceAndRetryRestoresSelectedDetail() = runBlocking {
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setResponseCode(503).setBody("{}"))
            server.enqueue(MockResponse().setBody("[" + coupon.replace("0.75", "0.25") + "]"))
            server.start()
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
            try {
                val controller = CouponController(scope)
                controller.bind(server.url("/").toString(), "fake-session")
                controller.select(wireJson.parseToJsonElement(coupon).jsonObject)
                waitFor { !controller.state.value.loading }
                assertNull(controller.state.value.selected)
                assertTrue(controller.state.value.coupons.isEmpty())
                controller.refresh()
                waitFor { !controller.state.value.loading }
                assertEquals("0.25", controller.state.value.selected!!.text("remaining_usd"))
                assertEquals(2, server.requestCount)
            } finally { scope.cancel() }
        }
    }

    @Test fun abandoningSignedOutCouponDoesNotResumeAfterSignIn() = runBlocking {
        val controller = CouponController(this)
        val origin = "https://app.keyala.io"
        controller.bind(origin, null)
        controller.openCode(code)
        controller.close(abandon = true)
        controller.bind(origin, "fake-session", resumeSignIn = true)
        assertFalse(controller.state.value.visible)
        assertNull(controller.state.value.code)
        assertNull(controller.state.value.preview)
    }

    @Test fun backReturnsFromPreviewAndDetailToListThenClosesWithoutRefetching() = runBlocking {
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setBody(offer()))
            repeat(3) { server.enqueue(MockResponse().setBody("[$coupon]")) }
            server.start()
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
            try {
                val controller = CouponController(scope)
                controller.bind(server.url("/").toString(), "fake-session")
                controller.openCode(code)
                waitFor { !controller.state.value.loading }
                controller.back()
                waitFor { !controller.state.value.loading }
                assertTrue(controller.state.value.visible)
                assertNull(controller.state.value.code)
                assertNull(controller.state.value.selected)
                controller.select(controller.state.value.coupons.single())
                waitFor { !controller.state.value.loading }
                controller.back()
                waitFor { !controller.state.value.loading }
                assertTrue(controller.state.value.visible)
                assertNull(controller.state.value.selected)
                controller.back()
                assertFalse(controller.state.value.visible)
                assertEquals(4, server.requestCount)
            } finally { scope.cancel() }
        }
    }

}
