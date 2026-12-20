package io.keyala.android.extended

import kotlinx.coroutines.test.runTest
import org.junit.Assert.*
import org.junit.Test
import java.io.IOException

class AccessTest {
    private val open = Availability(true, true, true)
    private val clock = ClockSample(1000, 100)
    private val review = Review("account", "1", enabled = true, pairingId = "agent", pairingDeadlineMs = 2000)
    private val source = Snapshot(open, review, clock)
    private val extend = Change.Connect(Pairing.Month)

    @Test fun requiresAllGates() {
        assertFalse(Availability().allowed)
        for (gate in listOf(open.copy(development = false), open.copy(online = false),
            open.copy(capability = null), open.copy(capability = false))) {
            assertFalse(source.copy(availability = gate).valid(extend, 100))
        }
    }

    @Test fun exactOptionsOnly() {
        assertEquals(Wait.TenMinutes, Wait.parse(null))
        assertEquals(Pairing.Day, Pairing.parse(null))
        assertEquals(Wait.entries, listOf(600, 1800, 3600, 86400).map { Wait.parse(it) })
        assertEquals(Pairing.entries, listOf(86400, 604800, 1209600, 2592000).map { Pairing.parse(it) })
        assertThrows(NoSuchElementException::class.java) { Wait.parse(601) }
        assertThrows(NoSuchElementException::class.java) { Pairing.parse(0) }
    }

    @Test fun serverDeadlineAndWarning() {
        assertNull(clock.now(99))
        assertEquals(1500L, clock.now(600))
        val pending = Pending("id", 1000, 602000)
        assertFalse(pending.needsReview(600999))
        assertTrue(pending.needsReview(601000))
        assertEquals(1L, pending.remaining(601999))
        assertEquals(0L, pending.remaining(602000))
        assertFalse(pending.needsReview(602000))
        assertFalse(pending.copy(expiresMs = 601000).needsReview(601000))
    }

    @Test fun consentEveryTime() {
        val off = source.copy(review = Review("a", "1"))
        assertTrue(off.valid(Change.Enable, 100))
        assertTrue(off.review.requiresVerification(Change.Enable))
        assertFalse(off.valid(extend, 100))
        assertFalse(off.valid(Change.Waiting(Wait.Day), 100))
        assertTrue(review.requiresVerification(Change.Waiting(Wait.Hour)))
        assertFalse(review.requiresVerification(Change.Connect(Pairing.Day)))
        assertTrue(review.requiresVerification(extend))
        assertFalse(source.valid(Change.Disable, 100))
        assertFalse(source.copy(review = review.copy(pairingId = null)).valid(extend, 100))
    }

    @Test fun noWriteAfterCancelledOrFailedVerification() = runTest {
        suspend fun attempt(verify: suspend () -> Boolean) =
            confirm(source, extend, { 100 }, verify, { error("unexpected refresh") }) { _, _ -> error("write") }
        assertEquals(Outcome.Cancelled, attempt { false })
        assertEquals(Outcome.VerificationFailed, attempt { throw IllegalStateException() })
    }

    @Test fun changedOrExpiredAfterVerification() = runTest {
        for (latest in listOf(null, source.copy(availability = Availability()),
            source.copy(review = review.copy(account = "other")), source.copy(review = review.copy(revision = "2")),
            source.copy(review = review.copy(pairingId = "other")), source.copy(clock = ClockSample(2000, 100)))) {
            assertEquals(Outcome.Stale, confirm(source, extend, { 100 }, { true }, { latest }) { _, _ -> true })
        }
    }

    @Test fun shorteningAndRevocationNeedNoVerification() = runTest {
        val settings = source.copy(review = review.copy(wait = Wait.Day, pairingId = null))
        for (action in listOf(Change.Disable, Change.Waiting(Wait.Hour))) {
            assertEquals(Outcome.Saved, confirm(settings, action, { 100 }, { error("prompt") }, { settings }) {
                before, change -> before == settings.review && change == action
            })
        }
    }

    @Test fun offlineAndSaveFailureDoNotApply() = runTest {
        assertEquals(Outcome.SaveFailed, confirm(source, extend, { 100 }, { true }, { throw IOException() }) { _, _ -> true })
        assertEquals(Outcome.SaveFailed, confirm(source, extend, { 100 }, { true }, { source }) { _, _ -> false })
    }
}
