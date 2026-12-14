package io.keyala.android

import java.time.ZonedDateTime
import org.junit.Assert.*
import org.junit.Test

class SupportReportTest {
    private val id = "req_0123456789ABCDEF"
    private val time = ZonedDateTime.parse("2026-12-13T09:00:00+09:00[Asia/Tokyo]")

    @Test fun independentConsent() {
        val report = ReportContext("failed", "upstream_error", id)
        val snapshot = report.diagnostics("https://staging.keyala.io", "Fixture", "ja", time)
        assertTrue(snapshot.contains("staging") && snapshot.contains("failed/upstream_error"))
        assertTrue(snapshot.contains("+09:00") && !snapshot.contains("Asia/Tokyo") && !snapshot.contains(id))
        assertEquals("Retry", report.body("Retry", null, false))
        assertEquals(id, report.body("", null, true))
        assertEquals(snapshot, report.body("", snapshot, false))
        assertEquals("Retry\n\n$snapshot\n\n$id", report.body("Retry", snapshot, true))
    }

    @Test fun unknownValuesAreNeverEchoed() {
        for (secret in listOf("fake-private-prompt", "fake-response", "Authorization: Bearer fake", "KC-fake", "coupon-fake", "$id\n")) {
            val report = ReportContext(secret, "no_key $secret", secret)
            val snapshot = report.diagnostics("https://custom.example/$secret", "Fixture", "ja", time)
            assertNull(report.requestID)
            assertTrue(snapshot.contains("custom") && snapshot.endsWith("general"))
            assertFalse(report.body("", snapshot, true).contains(secret))
        }
    }
}
