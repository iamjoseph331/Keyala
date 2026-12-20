package io.keyala.android

import java.time.LocalDateTime
import java.time.ZoneId
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.*
import org.junit.Test

class ActivityDisplayTest {
    @Test fun localDayAndTimeCrossMidnightTogether() {
        val row = json("created_at" to "2026-12-17T15:03:42.123Z")
        assertEquals(LocalDateTime.of(2026, 12, 18, 0, 3), row.activityTime(ZoneId.of("Asia/Tokyo")))
        assertEquals(LocalDateTime.of(2026, 12, 17, 7, 3), row.activityTime(ZoneId.of("America/Los_Angeles")))
        assertNull(json("created_at" to "invalid").activityTime())
    }

    @Test fun expiredRequestsDoNotShowAnEstimateOrHideReportedCharges() {
        val expired = buildJsonObject {
            put("status", "expired")
            put("estimated_usd", "0.02")
            put("actual_usd", JsonNull)
        }
        assertEquals("$0.00", expired.actualAmount())
        assertEquals("$0.00", json("status" to "expired", "actual_usd" to "0").actualAmount())
        assertEquals("$0.001", json("status" to "expired", "actual_usd" to "0.001").actualAmount())
        assertNull(json("status" to "completed").actualAmount())
    }

    @Test fun expiryTakesPrecedenceOverCouponChanges() {
        fun withCoupon(status: String) = buildJsonObject {
            put("status", status)
            put("coupon", json("remaining_usd" to "0.50"))
        }
        assertEquals("request_expired", withCoupon("expired").decisionChangeError())
        assertEquals("request_expired", json("status" to "expired").decisionChangeError())
        assertEquals("request_updated", json("grant_kind" to "agent").decisionChangeError())
        assertEquals("request_changed", withCoupon("pending").decisionChangeError())
    }
}
