package io.keyala.android

import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.*
import org.junit.Test
import java.time.Instant
import java.util.Locale

class ProviderUsageTest {
    @Test fun formatsMoneyAndCharactersWithoutTurningUnknownIntoZero() {
        val dollars = buildJsonObject { put("unit", "usd"); put("used", 0); put("remaining", 0.125); put("limit", 0.00000001) }
        val characters = buildJsonObject { put("unit", "characters"); put("used", 1234); put("remaining", 0) }
        assertEquals("USD 0", snapshotAmount(dollars, "used", Locale.US))
        assertEquals("USD 0.125", snapshotAmount(dollars, "remaining", Locale.US))
        assertEquals("USD 0.00000001", snapshotAmount(dollars, "limit", Locale.US))
        assertEquals("1,234", snapshotAmount(characters, "used", Locale.US))
        assertEquals("0", snapshotAmount(characters, "remaining", Locale.US))
        assertNull(snapshotAmount(characters, "limit", Locale.US))
        assertNull(snapshotAmount(json("unit" to "future", "used" to "0"), "used", Locale.US))
    }

    @Test fun staleBeginsAfterTwentyFourHours() {
        val synced = "2026-12-01T12:00:00Z"
        assertFalse(staleSnapshot(synced, Instant.parse("2026-12-02T12:00:00Z")))
        assertTrue(staleSnapshot(synced, Instant.parse("2026-12-02T12:00:01Z")))
        assertFalse(staleSnapshot("", Instant.parse("2026-12-02T12:00:01Z")))
    }
}
