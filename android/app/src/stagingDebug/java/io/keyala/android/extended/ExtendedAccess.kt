package io.keyala.android.extended

import android.os.SystemClock
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.LifecycleResumeEffect
import io.keyala.android.R
import io.keyala.android.platform.Identity
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private fun date(ms: Long) = DateTimeFormatter.ofLocalizedDateTime(FormatStyle.MEDIUM)
    .withZone(ZoneId.systemDefault()).format(Instant.ofEpochMilli(ms))

@Composable
private fun duration(seconds: Int) = when {
    seconds <= 1800 -> stringResource(R.string.extended_minutes, seconds / 60)
    seconds <= 86400 -> stringResource(R.string.extended_hours, seconds / 3600)
    else -> stringResource(R.string.extended_days, seconds / 86400)
}

@Composable
private fun ClockSample.current(): Long? {
    val time by produceState(now(SystemClock.elapsedRealtime()), this) {
        while (true) {
            value = now(SystemClock.elapsedRealtime())
            delay(500)
        }
    }
    return time
}

// No navigation entry. Reload on resume and after each operation, never apply
// a local preference optimistically. The host invalidates source on disconnect.
@Composable
internal fun ExtendedAccess(
    source: Snapshot,
    identity: Identity,
    refresh: suspend () -> Snapshot?,
    simulate: suspend (Review, Change) -> Boolean,
    reject: (String) -> Unit
) {
    if (!source.availability.allowed) return
    key(source) {
        val scope = rememberCoroutineScope()
        var snapshot by remember { mutableStateOf<Snapshot?>(null) }
        var choice by remember { mutableStateOf<Change?>(null) }
        var busy by remember { mutableStateOf(false) }
        var outcome by remember { mutableStateOf<Outcome?>(null) }
        var resumed by remember { mutableStateOf(false) }
        var reload by remember { mutableIntStateOf(0) }
        LifecycleResumeEffect(Unit) {
            resumed = true
            reload++
            onPauseOrDispose {
                resumed = false
                snapshot = null
                choice = null
            }
        }
        LaunchedEffect(resumed, reload, busy) {
            if (!resumed || busy) return@LaunchedEffect
            snapshot = try {
                refresh()?.takeIf { it.availability.allowed && it.review.account == source.review.account &&
                    it.review.pairingId == source.review.pairingId && it.review.pending?.id == source.review.pending?.id }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                null
            }
            if (snapshot == null) outcome = Outcome.Stale
        }

        Column {
            when (outcome) {
                Outcome.Cancelled, Outcome.VerificationFailed -> Text(stringResource(R.string.extended_auth))
                Outcome.Stale -> Text(stringResource(R.string.extended_stale))
                Outcome.SaveFailed -> Text(stringResource(R.string.extended_failed))
                else -> Unit
            }
            if (busy) {
                CircularProgressIndicator()
                return@Column
            }
            val current = snapshot
            if (current == null) {
                TextButton(onClick = { reload++ }) { Text(stringResource(R.string.extended_refresh)) }
                return@Column
            }
            val now = current.clock.current() ?: return@Column
            val review = current.review
            val pending = review.pending
            if (pending != null) {
                PendingDeadline(pending, now, reject)
                return@Column
            }
            Text(stringResource(R.string.extended_title), style = MaterialTheme.typography.titleMedium)
            if (review.pairingId == null) {
                TextButton(onClick = { choice = if (review.enabled) Change.Disable else Change.Enable }) {
                    Text(stringResource(if (review.enabled) R.string.extended_disable else R.string.extended_enable))
                }
                if (review.enabled) {
                    Text(stringResource(R.string.extended_wait))
                    Wait.entries.forEach { value ->
                        TextButton(enabled = value != review.wait, onClick = { choice = Change.Waiting(value) }) {
                            Text(duration(value.seconds))
                        }
                    }
                }
            } else if (review.enabled) {
                Text(stringResource(R.string.extended_pair))
                if (now >= (review.pairingDeadlineMs ?: 0)) Text(stringResource(R.string.extended_expired))
                else Pairing.entries.forEach { value ->
                    TextButton(onClick = { choice = Change.Connect(value) }) { Text(duration(value.seconds)) }
                }
            }
            val change = choice ?: return@Column
            Consent(review, change, now, dismiss = { choice = null }) {
                if (!busy) {
                    busy = true
                    choice = null
                    snapshot = null
                    outcome = null
                    scope.launch {
                        outcome = confirm(current, change, SystemClock::elapsedRealtime, identity::verifyDevice,
                            refresh) { latest, action -> resumed && simulate(latest, action) }
                        busy = false
                    }
                }
            }
        }
    }
}

@Composable
private fun Consent(review: Review, change: Change, now: Long, dismiss: () -> Unit, accept: () -> Unit) {
    val verify = review.requiresVerification(change)
    AlertDialog(
        onDismissRequest = dismiss,
        title = { Text(stringResource(R.string.extended_title)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                when (change) {
                    Change.Enable -> Text(stringResource(R.string.extended_unlock))
                    Change.Disable -> {
                        Text(stringResource(R.string.extended_reset))
                        Text(stringResource(R.string.extended_revoke) + " (" + review.revoke.size + ")")
                        review.revoke.forEach { Text(it) }
                        Text(stringResource(R.string.extended_stop) + " (" + review.cancel.size + ")")
                        review.cancel.forEach { Text(it) }
                    }
                    is Change.Waiting -> Comparison(review.wait.seconds, change.value.seconds, now, R.string.extended_scope)
                    is Change.Connect -> {
                        Text(review.pairingId.orEmpty())
                        Comparison(Pairing.Day.seconds, change.value.seconds, now, R.string.extended_once)
                    }
                }
                if (verify) Text(stringResource(R.string.extended_warning))
            }
        },
        dismissButton = { TextButton(onClick = dismiss) { Text(stringResource(R.string.extended_cancel)) } },
        confirmButton = {
            TextButton(onClick = accept, enabled = change !is Change.Connect || now < (review.pairingDeadlineMs ?: 0)) {
                Text(stringResource(if (verify) R.string.extended_agree else R.string.extended_confirm))
            }
        }
    )
}

@Composable
private fun Comparison(old: Int, new: Int, now: Long, scope: Int) {
    Text(duration(old) + " → " + duration(new))
    Text(stringResource(scope))
    Text(stringResource(R.string.extended_estimate, date(now + new * 1000L)))
}

@Composable
private fun PendingDeadline(request: Pending, now: Long, reject: (String) -> Unit) {
    Text(stringResource(R.string.extended_times, date(request.createdMs), date(request.expiresMs)))
    val seconds = (request.remaining(now) + 999) / 1000
    if (seconds <= 0) {
        Text(stringResource(R.string.extended_expired))
        return
    }
    Text(stringResource(R.string.extended_remaining,
        String.format(Locale.ROOT, "%02d:%02d:%02d", seconds / 3600, seconds / 60 % 60, seconds % 60)))
    if (request.needsReview(now)) Text(stringResource(R.string.extended_old), color = MaterialTheme.colorScheme.error)
    TextButton(onClick = { reject(request.id) }) { Text(stringResource(R.string.extended_reject)) }
}
