package io.keyala.android

import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.lifecycle.ViewModelProvider
import okhttp3.mockwebserver.*
import org.junit.*
import java.net.InetAddress

class ReviewNavigationTest {
    @get:Rule val ui = createAndroidComposeRule<MainActivity>()
    private val server = MockWebServer()
    private lateinit var vm: KeyalaViewModel
    private val coupon = """{"id":"ticket","app":{"name":"Demo"},"remaining_usd":1,"status":"active","vendor":"openai"}"""
    private val row = """{"id":"req_test","grant_id":"live","model":"Demo model","vendor":"openai","status":"completed","app":{"name":"Receipt"},"coupon":$coupon}"""

    @Volatile private var paged = false
    private fun historyRows(from: Int, to: Int) = (from..to).joinToString(",", "[", "]") {
        row.replace("req_test", "req_$it")
    }
    @Volatile private var balance = "1.0"
    @Volatile private var approvals = 0
    @Volatile private var previews = 0
    @Volatile private var posted = false

    @Before fun start() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                if (request.method == "POST") posted = true
                val data = when (request.path) {
                    "/v1/me/connect/KY-ABCD" -> {
                        previews++
                        if (previews == 1) """{"kind":"app","vendor":"openai","app":{"name":"Before"},"coupon":{"batch_id":"batch","per_coupon_usd":1},"coupon_auto_applied":true,"keys":[{"vendor":"openai","id":"key_demo"}]}"""
                        else """{"kind":"app","vendor":"openai","app":{"name":"After"}}"""
                    }
                    "/v1/me/connect/KY-ABCD/approve" -> {
                        approvals++
                        return MockResponse().setResponseCode(409).setBody("""{"error":{"type":"coupon_unavailable"}}""")
                    }
                    "/v1/me/connect/KY-TEST" -> """{"kind":"app","vendor":"openai","app":{"name":"Replacement"}}"""
                    "/v1/me/grants" -> """[{"id":"live","app":{"name":"Demo"},"vendor":"openai"}]"""
                    "/v1/me/coupons" -> "[$coupon]"
                    "/v1/me/requests?limit=51" -> if (paged) historyRows(1, 51) else "[$row]"
                    "/v1/me/requests?limit=51&before_id=req_50" -> historyRows(51, 100)
                    "/v1/me/requests/req_test" -> row
                    "/v1/me/requests/req_pending" -> """{"id":"req_pending","grant_kind":"app","status":"pending","vendor":"openai","coupon":{"id":"ticket","status":"active","remaining_usd":$balance}}"""
                    "/v1/me", "/v1/me/preferences" -> "{}"
                    else -> "[]"
                }
                return MockResponse().setBody(data)
            }
        }
        server.start(InetAddress.getByName("127.0.0.1"), 0)
        ui.runOnIdle {
            vm = ViewModelProvider(ui.activity)[KeyalaViewModel::class.java]
            check(vm.session.value == null) { "Run on a clean test device" }
            vm.server.value = "http://127.0.0.1:${server.port}"
            vm.session.value = StoredSession("fixture", User("demo", "", "password"))
            vm.coupons.bind(vm.server.value, "fixture")
            vm.openGrantAlert("live")
        }
        ui.waitUntil(10000) { vm.grants.value.isNotEmpty() && vm.alertGrant.value == null }
    }

    @After fun stop() { server.shutdown() }

    private fun openAndCloseReceipt() {
        ui.onAllNodesWithText("Demo model", substring = true).onLast().performScrollTo().performClick()
        ui.waitUntil(5000) { vm.detail.value != null }
        ui.onNodeWithText("Receipt").assertIsDisplayed()
        ui.runOnIdle { vm.closeRequest() }
        ui.onAllNodesWithText("Demo model", substring = true).onLast().assertExists()
    }

    @Test fun preservesAppAndCouponActivity() {
        ui.onNodeWithText(ui.activity.getString(R.string.shell_activity)).performScrollTo().performClick()
        openAndCloseReceipt()
        ui.runOnIdle {
            vm.coupons.openList()
            vm.coupons.select(json("id" to "ticket"))
        }
        ui.waitUntil(5000) { !vm.coupons.state.value.loading }
        openAndCloseReceipt()
        Assert.assertEquals("ticket", vm.coupons.state.value.selected?.text("id"))
    }

    @Test fun changedBalanceUpdatesSheetAndBlocksPost() {
        ui.runOnIdle { vm.showRequest("req_pending") }
        ui.waitUntil(5000) { vm.detail.value?.text("id") == "req_pending" }
        ui.runOnIdle {
            vm.requestDecision("req_pending", vm.requestRevision, true, null) {
                balance = "0.9"
                true
            }
        }
        ui.waitUntil(5000) { vm.error.value == "request_changed" }
        ui.onNodeWithText(ui.activity.getString(R.string.request_changed)).assertIsDisplayed()
        Assert.assertEquals("0.9", vm.detail.value!!.obj("coupon").text("remaining_usd"))
        Assert.assertFalse(posted)
    }

    @Test fun expiredCouponReloadsOnceAndDoesNotRetryWithPersonalKey() {
        ui.runOnIdle { vm.reviewConnectCode("KY-ABCD") }
        ui.waitUntil(5000) { vm.preview.value != null }
        ui.onNodeWithText(ui.activity.getString(R.string.hub_mykey)).assertExists()
        ui.runOnIdle {
            vm.decideLink(vm.link.value!!, vm.linkRevision, "approve", policy("ask", ""), { true })
        }
        ui.waitUntil(5000) { vm.preview.value?.obj("app")?.text("name") == "After" }
        ui.onNodeWithText(ui.activity.getString(R.string.connect_coupon_unavailable)).assertIsDisplayed()
        Assert.assertEquals(1, approvals)
        Assert.assertEquals(2, previews)
    }

    @Test fun newConnectionReplacesDeferredAddKeyFlow() {
        ui.runOnIdle { vm.reviewConnectCode("KY-TEST") }
        ui.waitUntil(5000) { vm.preview.value != null }
        ui.onNodeWithText(ui.activity.getString(R.string.shell_add)).performClick()
        ui.waitForIdle()
        ui.runOnIdle { vm.reviewConnectCode("KY-ABCD") }
        ui.waitUntil(5000) { vm.preview.value?.obj("app")?.text("name") == "Before" }
        ui.onNodeWithText("Before").assertIsDisplayed()
        Assert.assertFalse(posted)
    }

    @Test fun fullFinalPageHidesLoadMoreEvenAfterRefresh() {
        paged = true
        ui.runOnIdle { vm.refresh() }
        ui.waitUntil(8000) { vm.hasMoreHistory.value }
        ui.runOnIdle { vm.moreHistory() }
        ui.waitUntil(8000) { !vm.hasMoreHistory.value && vm.history.value.last().text("id") == "req_100" }
        paged = false
        ui.runOnIdle { vm.refresh() }
        ui.waitUntil(8000) { vm.history.value.size == 1 }
        Assert.assertFalse(vm.hasMoreHistory.value)
    }

    @Test fun notificationTapRequiresTheReceivingSession() {
        val tag = java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(
            java.security.MessageDigest.getInstance("SHA-256").digest("fixture".toByteArray()))
        val activity = ui.activity
        val instrumentation = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation()
        fun tap(sessionTag: String?) = ui.runOnIdle {
            instrumentation.callActivityOnNewIntent(activity, android.content.Intent(activity.intent)
                .putExtra("request_id", "req_test").putExtra("session_tag", sessionTag))
        }
        tap(null)
        tap("old-session")
        ui.waitForIdle()
        Assert.assertNull(vm.detail.value)
        tap(tag)
        ui.waitUntil(5000) { vm.detail.value?.text("id") == "req_test" }
        ui.runOnIdle {
            vm.closeRequest()
            vm.session.value = vm.session.value!!.copy(session_token = "different-session")
        }
        tap(tag)
        ui.waitForIdle()
        Assert.assertNull(vm.detail.value)
    }

    @Test fun missingGrantIsConsumedOnEveryTap() {
        repeat(2) {
            ui.runOnIdle { vm.openGrantAlert("gone") }
            ui.waitUntil(5000) { vm.error.value == "connection_ended" }
            ui.onNodeWithText(ui.activity.getString(R.string.connection_ended)).assertIsDisplayed()
            ui.runOnIdle {
                Assert.assertNull(vm.alertGrant.value)
                vm.error.value = null
            }
        }
    }
}
