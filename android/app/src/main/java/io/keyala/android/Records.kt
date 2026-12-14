package io.keyala.android

import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import kotlinx.serialization.json.JsonObject
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

internal data class BlockedCalls(val since: Instant, val total: Long, val byReason: Map<String, Long>)

internal fun JsonObject.blockedCalls(): BlockedCalls? {
    val stats = obj("blocked_30d")
    val since = runCatching { Instant.parse(stats.text("since")) }.getOrNull() ?: return null
    val total = stats.text("total").toLongOrNull() ?: return null
    val reasons = stats["by_reason"] as? JsonObject ?: return null
    return BlockedCalls(since, total, buildMap {
        for (reason in reasons.keys.sorted()) {
            val count = reasons.text(reason).toLongOrNull() ?: continue
            if (count >= 0) put(reason, count)
        }
    })
}

internal fun JsonObject.recordNotes(): List<Int> = buildList {
    when (text("decided_source")) {
        "app" -> add(R.string.records_app)
        "policy" -> add(R.string.records_policy)
        "expiry" -> add(R.string.records_expiry)
        "grant_revoked" -> add(R.string.records_grant_revoked)
        "stop_all" -> add(R.string.records_stop_all)
        "app_deleted" -> add(R.string.records_app_deleted)
        "claim_refused" -> add(R.string.records_claim_refused)
        "coupon_revoked" -> add(R.string.records_coupon_revoked)
        "coupon_closed" -> add(R.string.records_coupon_closed)
    }
    if (text("status") != "uncertain") return@buildList
    when (text("uncertain_reason")) {
        "startup_recovery" -> add(R.string.records_startup_recovery)
        "timeout" -> add(R.string.records_timeout)
        "network" -> add(R.string.records_network)
        "response_cut" -> add(R.string.records_response_cut)
        "stuck" -> add(R.string.records_stuck)
    }
    when (obj("review").text("verdict")) {
        "executed" -> add(R.string.records_executed)
        "not_executed" -> add(R.string.records_not_executed)
        "still_unknown" -> add(R.string.records_still_unknown)
    }
}

internal fun blockedReason(reason: String): Int? = when (reason) {
    "cost_over_limit" -> R.string.blocked_cost_over_limit
    "cost_not_estimable" -> R.string.blocked_cost_not_estimable
    "model_not_allowed" -> R.string.blocked_model_not_allowed
    "model_not_priced" -> R.string.blocked_model_not_priced
    "model_not_routable" -> R.string.blocked_model_not_routable
    "vendor_mismatch" -> R.string.blocked_vendor_mismatch
    "invalid_request" -> R.string.blocked_invalid_request
    "unsupported_option" -> R.string.blocked_unsupported_option
    "unsupported_content" -> R.string.blocked_unsupported_content
    "streaming_unsupported" -> R.string.blocked_streaming_unsupported
    "input_too_large" -> R.string.blocked_input_too_large
    "max_tokens_too_large" -> R.string.blocked_max_tokens_too_large
    "idempotency_conflict" -> R.string.blocked_idempotency_conflict
    "idempotency_key_required" -> R.string.blocked_idempotency_key_required
    "too_many_pending" -> R.string.blocked_too_many_pending
    "rate_limited" -> R.string.blocked_rate_limited
    "audio_storage_full" -> R.string.blocked_audio_storage_full
    "agents_disabled" -> R.string.blocked_agents_disabled
    "no_key" -> R.string.blocked_no_key
    "insufficient_allowance" -> R.string.blocked_insufficient_allowance
    "coupon_exhausted" -> R.string.blocked_coupon_exhausted
    "coupon_expired" -> R.string.blocked_coupon_expired
    "coupon_model_not_allowed" -> R.string.blocked_coupon_model_not_allowed
    "coupon_revoked" -> R.string.records_coupon_revoked
    "coupon_closed" -> R.string.records_coupon_closed
    else -> null
}

@Composable
internal fun BlockedSummary(grant: JsonObject) {
    val blocked = grant.blockedCalls() ?: return
    val since = DateTimeFormatter.ofLocalizedDateTime(FormatStyle.MEDIUM, FormatStyle.SHORT)
        .withZone(ZoneId.systemDefault()).format(blocked.since)
    Text(stringResource(R.string.records_blocked) + "  " + blocked.total)
    Hint(stringResource(R.string.records_since, since))
    blocked.byReason.forEach { (reason, count) ->
        val label = blockedReason(reason)?.let { stringResource(it) } ?: reason
        Hint("$label  $count")
    }
}

@Composable
internal fun RecordNotes(request: JsonObject) {
    request.recordNotes().forEach { Hint(stringResource(it)) }
}

@Composable
internal fun PrivacyDetails() {
    var show by rememberSaveable { mutableStateOf(false) }
    val title = stringResource(R.string.records_privacy)
    TextButton(onClick = { show = true }) { Text(title) }
    if (show) ReviewDialog(title, { show = false }) {
        Hint(stringResource(R.string.records_privacy0))
        Hint(stringResource(R.string.records_privacy1))
        Hint(stringResource(R.string.elevenlabs_speech))
        Hint(stringResource(R.string.records_privacy3))
        Hint(stringResource(R.string.records_privacy4))
        Hint(stringResource(R.string.records_privacy5))
        Hint(stringResource(R.string.records_privacy6))
        Hint(stringResource(R.string.records_privacy7))
        Hint(stringResource(R.string.records_privacy8))
        Hint(stringResource(R.string.records_privacy9))
    }
}
