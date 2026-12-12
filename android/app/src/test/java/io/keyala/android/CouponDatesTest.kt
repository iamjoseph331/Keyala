package io.keyala.android

import java.time.ZoneId
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CouponDatesTest {
    private val instant = "2026-12-11T16:30:00Z"

    @Test fun formatsInstantUsingRequestedZoneAndLocale() {
        val tokyo = couponDate(instant, Locale.US, ZoneId.of("Asia/Tokyo"))
        val losAngeles = couponDate(instant, Locale.US, ZoneId.of("America/Los_Angeles"))

        assertTrue("Tokyo conversion should cross into December 12: $tokyo", tokyo.contains("Dec 12, 2026"))
        assertTrue("US conversion should remain on December 11: $losAngeles", losAngeles.contains("Dec 11, 2026"))
        assertNotEquals(tokyo, losAngeles)
    }

    @Test fun supportsEnglishJapaneseAndTraditionalChineseLocales() {
        val tokyo = ZoneId.of("Asia/Tokyo")
        val english = couponDate(instant, Locale.US, tokyo)
        val japanese = couponDate(instant, Locale.JAPAN, tokyo)
        val traditionalChinese = couponDate(instant, Locale.forLanguageTag("zh-TW"), tokyo)

        assertTrue(english.contains("Dec 12, 2026"))
        assertTrue(japanese.contains("2026"))
        assertTrue(japanese.contains("12"))
        assertTrue(traditionalChinese.contains("2026"))
        assertTrue(traditionalChinese.contains("12"))
        assertNotEquals(english, japanese)
        assertNotEquals(english, traditionalChinese)
    }

    @Test fun returnsInvalidAndEmptyValuesUnchanged() {
        val invalid = "not-an-instant"
        assertEquals(invalid, couponDate(invalid, Locale.US, ZoneId.of("Asia/Tokyo")))
        assertEquals("", couponDate("", Locale.JAPAN, ZoneId.of("America/Los_Angeles")))
    }
}
