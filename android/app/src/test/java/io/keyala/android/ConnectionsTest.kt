package io.keyala.android

import io.keyala.android.platform.acceptsCategory
import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Test

class ConnectionsTest {
    @Test fun notificationCategoriesAreIndependentAndUnknownIsIgnored() {
        for (requests in listOf(true, false)) for (daily in listOf(true, false)) {
            assertEquals(requests, acceptsCategory("KEYALA_REQUEST", requests, daily))
            assertEquals(daily, acceptsCategory("KEYALA_ALERT", requests, daily))
            assertFalse(acceptsCategory(null, requests, daily))
            assertFalse(acceptsCategory("OTHER", requests, daily))
        }
    }

    @Test fun neverInferCouponLimitFromRemaining() {
        val coupon = json("remaining_usd" to "1.64")
        assertNull(coupon.couponFraction(null))
        assertNull(coupon.couponFraction("0".toBigDecimal()))
        assertNull(coupon.couponFraction("1".toBigDecimal()))
        assertEquals(.82f, coupon.couponFraction("2".toBigDecimal())!!, .0001f)
    }

    @Test fun needsKeyChecksVendorStatusAndFundingSource() {
        val grant = json("key_id" to "a", "vendor" to "openai", "billing_vendor" to "openrouter")
        val key = json("id" to "a", "vendor" to "openrouter", "status" to "active")
        assertFalse(grant.needsPersonalKey(listOf(key)))
        assertTrue(grant.needsPersonalKey(emptyList()))
        assertTrue(grant.needsPersonalKey(listOf(JsonObject(key + ("status" to JsonPrimitive("removed"))))))
        assertTrue(grant.needsPersonalKey(listOf(JsonObject(key + ("vendor" to JsonPrimitive("openai"))))))
        assertFalse(JsonObject(grant + ("coupon" to json("status" to "exhausted"))).needsPersonalKey(emptyList()))
    }

    @Test fun accountSummaryDoesNotShowEmail() {
        assertEquals("d•••@e•••.invalid", maskedEmail("demo@example.invalid"))
        assertEquals("—", maskedEmail("invalid"))
    }
}
