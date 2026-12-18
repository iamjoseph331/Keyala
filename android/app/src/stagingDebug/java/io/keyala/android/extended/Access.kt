package io.keyala.android.extended

import kotlinx.coroutines.CancellationException

internal data class Availability(
    val development: Boolean = false,
    val capability: Boolean? = null,
    val online: Boolean = false
) {
    val allowed get() = development && capability == true && online
}

internal enum class Wait(val seconds: Int) {
    TenMinutes(600), ThirtyMinutes(1800), Hour(3600), Day(86400);

    companion object {
        fun parse(seconds: Int?) = entries.single { it.seconds == (seconds ?: TenMinutes.seconds) }
    }
}

internal enum class Pairing(val seconds: Int) {
    Day(86400), Week(604800), Fortnight(1209600), Month(2592000);

    companion object {
        fun parse(seconds: Int?) = entries.single { it.seconds == (seconds ?: Day.seconds) }
    }
}

internal data class ClockSample(val serverMs: Long, val elapsedMs: Long) {
    fun now(elapsed: Long): Long? {
        if (elapsedMs < 0 || elapsed < elapsedMs || serverMs < 0) return null
        return (serverMs + (elapsed - elapsedMs)).takeIf { it >= serverMs }
    }
}

internal data class Pending(val id: String, val createdMs: Long, val expiresMs: Long) {
    fun remaining(now: Long): Long =
        if (createdMs >= 0 && now in createdMs until expiresMs) expiresMs - now else 0
    fun needsReview(now: Long) = remaining(now) > 0 && now - createdMs >= 600_000
}

// Local presentation inputs only. A new pairing always starts at 24 hours.
internal data class Review(
    val account: String,
    val revision: String,
    val enabled: Boolean = false,
    val wait: Wait = Wait.TenMinutes,
    val pairingId: String? = null,
    val pairingDeadlineMs: Long? = null,
    val pending: Pending? = null,
    val revoke: List<String> = emptyList(),
    val cancel: List<String> = emptyList()
)

internal data class Snapshot(val availability: Availability, val review: Review, val clock: ClockSample)

internal sealed interface Change {
    data object Enable : Change
    data object Disable : Change
    data class Waiting(val value: Wait) : Change
    data class Connect(val value: Pairing) : Change
}

internal fun Review.requiresVerification(change: Change) = when (change) {
    Change.Enable -> true
    Change.Disable -> false
    is Change.Waiting -> change.value.seconds > wait.seconds
    is Change.Connect -> change.value != Pairing.Day
}

internal fun Snapshot.valid(change: Change, elapsed: Long): Boolean {
    val now = clock.now(elapsed) ?: return false
    if (!availability.allowed || review.account.isBlank() || review.revision.isBlank()) return false
    if (review.pending != null || (review.pairingId != null) != (change is Change.Connect)) return false
    return when (change) {
        Change.Enable -> !review.enabled && review.wait == Wait.TenMinutes
        Change.Disable -> review.enabled
        is Change.Waiting -> review.enabled && change.value != review.wait
        is Change.Connect -> review.enabled && !review.pairingId.isNullOrBlank() &&
            now < (review.pairingDeadlineMs ?: return false)
    }
}

internal enum class Outcome { Cancelled, VerificationFailed, Stale, SaveFailed, Saved }

// A local device check never authorizes a write. The isolated caller supplies
// a simulator only. Real proof, one-use challenge and atomic commit await KEYALA-67.
internal suspend fun confirm(
    original: Snapshot,
    change: Change,
    elapsed: () -> Long,
    verify: suspend () -> Boolean,
    refresh: suspend () -> Snapshot?,
    simulate: suspend (Review, Change) -> Boolean
): Outcome {
    if (!original.valid(change, elapsed())) return Outcome.Stale
    if (original.review.requiresVerification(change)) {
        try {
            if (!verify()) return Outcome.Cancelled
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            return Outcome.VerificationFailed
        }
    }
    return try {
        val latest = refresh() ?: return Outcome.Stale
        if (latest.review != original.review || !latest.valid(change, elapsed())) Outcome.Stale
        else if (simulate(latest.review, change)) Outcome.Saved else Outcome.SaveFailed
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        Outcome.SaveFailed
    }
}
